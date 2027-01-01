//! The models of the AIs: how much memory each one needs, how big its download is, whether it is
//! already on this computer, and how much memory the computer has.

use crate::tools::{self, GpuVendor};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// What a model asks for, in GB (the most it takes while it works on a song of about 4 minutes).
#[derive(Clone, Copy, Debug)]
pub struct Needs {
    /// memory of the graphics card; None: this one always runs on the processor
    pub vram: Option<f32>,
    /// memory of the computer when it runs on the processor
    pub ram: f32,
    /// megabytes of its download; None: it comes with the program
    pub download: Option<u32>,
}

const fn needs_of(vram: f32, ram: f32, mb: u32) -> Needs {
    Needs { vram: Some(vram), ram, download: Some(mb) }
}

/// Measured with a 4-minute song on an NVIDIA card, rounded up; the sizes of Whisper that weren't
/// measured follow its authors' own table.
pub fn needs(tool: &str, model: &str) -> Option<Needs> {
    Some(match (tool, model) {
        ("demucs", "htdemucs") => needs_of(1.5, 3.0, 84),
        ("demucs", "htdemucs_ft") => needs_of(1.5, 4.0, 336),
        ("demucs", "htdemucs_6s") => needs_of(1.5, 3.0, 55),
        ("demucs", "mdx_extra") => needs_of(4.0, 5.0, 670),
        ("karaoke", "UVR_MDXNET_KARA_2.onnx") => Needs { vram: None, ram: 3.5, download: Some(53) },
        ("karaoke", m) if tools::is_roformer(m) => needs_of(4.0, 4.0, 913),
        ("crepe", "tiny") => Needs { vram: Some(1.0), ram: 2.5, download: None },
        ("crepe", "full") => Needs { vram: Some(2.0), ram: 2.5, download: None },
        ("rmvpe", "rmvpe") => Needs { vram: None, ram: 1.0, download: None },
        ("whisper", "tiny") => needs_of(1.0, 1.5, 75),
        ("whisper", "base") => needs_of(1.0, 1.5, 145),
        ("whisper", "small") => needs_of(2.0, 2.5, 484),
        ("whisper", "medium") => needs_of(5.0, 5.0, 1530),
        ("whisper", "large-v3") => needs_of(10.0, 10.0, 3090),
        ("whisper", "turbo") => needs_of(6.0, 5.5, 1620),
        ("whisperx", "tiny") => needs_of(1.0, 1.5, 75),
        ("whisperx", "base") => needs_of(1.0, 1.5, 145),
        ("whisperx", "small") => needs_of(1.5, 2.5, 484),
        ("whisperx", "medium") => needs_of(3.0, 5.0, 1530),
        ("whisperx", "large-v3") => needs_of(4.0, 8.5, 3090),
        ("whisperx", "turbo") => needs_of(3.0, 5.0, 1620),
        _ => return None,
    })
}

/// This tool can run on this computer's graphics card.
pub fn can_use_card(tool: &str) -> bool {
    let g = tools::gpu();
    g.usable() && (tool != "whisperx" || g.vendor == GpuVendor::Nvidia)
}

// ---------------------------------------------------------------- the memory of this computer

/// Memory of this computer in GB (None: not known).
#[derive(Clone, Copy, Default, Debug)]
pub struct Memory {
    pub vram: Option<f32>,
    pub ram: Option<f32>,
}

/// Looked up once, in the background (asking the system may take a moment).
pub fn memory() -> Memory {
    static M: OnceLock<Memory> = OnceLock::new();
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        std::thread::spawn(|| {
            let _ = M.set(Memory { vram: card_memory(), ram: computer_memory() });
        });
    });
    M.get().copied().unwrap_or_default()
}

fn output_of(program: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new(program);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).to_string())
}

fn largest(lines: &str) -> Option<f64> {
    lines.lines().filter_map(|l| l.trim().parse::<f64>().ok()).reduce(f64::max).filter(|v| *v > 0.0)
}

fn card_memory() -> Option<f32> {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    match tools::gpu().vendor {
        GpuVendor::Nvidia => largest(&output_of("nvidia-smi", &["--query-gpu=memory.total", "--format=csv,noheader,nounits"])?).map(|mb| (mb / 1024.0) as f32),
        GpuVendor::Amd if cfg!(target_os = "linux") => {
            let all: Vec<String> = std::fs::read_dir("/sys/class/drm").ok()?.flatten().filter_map(|e| std::fs::read_to_string(e.path().join("device/mem_info_vram_total")).ok()).collect();
            largest(&all.join("\n")).map(|b| (b / GIB) as f32)
        }
        _ => None,
    }
}

fn computer_memory() -> Option<f32> {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if cfg!(target_os = "linux") {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb: f64 = t.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.trim().trim_end_matches("kB").trim().parse().ok()?;
        return Some((kb * 1024.0 / GIB) as f32);
    }
    let bytes = if cfg!(windows) {
        output_of("powershell", &["-NoProfile", "-Command", "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory"])
    } else {
        output_of("sysctl", &["-n", "hw.memsize"])
    };
    largest(&bytes?).map(|b| (b / GIB) as f32)
}

/// How well something fits in the memory there is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    Yes,
    /// it may run out if other programs are using it too
    Tight,
    No,
}

/// `spare`: the part of the memory that can be counted on (the system and the other programs
/// take the rest).
fn fit(need: f32, total: Option<f32>, spare: f32, most: f32) -> Option<Fit> {
    // (a computer sold with 8 GB says it has a little less)
    let total = total?;
    Some(if need <= total * spare {
        Fit::Yes
    } else if need <= total * most + 0.1 {
        Fit::Tight
    } else {
        Fit::No
    })
}

pub fn fits_card(need: f32, m: Memory) -> Option<Fit> {
    fit(need, m.vram, 0.8, 1.0)
}

pub fn fits_computer(need: f32, m: Memory) -> Option<Fit> {
    fit(need, m.ram, 0.6, 0.85)
}

// ---------------------------------------------------------------- what is already downloaded

/// The model is already on this computer, where its tool looks for it (downloaded whole).
pub fn on_disk(tool: &str, model: &str) -> bool {
    let Some(mb) = needs(tool, model).and_then(|n| n.download) else { return false };
    let whole = |p: &Path| size_of(p, 3) >= u64::from(mb) * 850_000;
    places(tool, model).iter().any(|p| whole(p)) || (tool == "demucs" && checkpoints_size(&torch_checkpoints(), model) >= u64::from(mb) * 850_000)
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn cache_dir() -> PathBuf {
    env_dir("XDG_CACHE_HOME").unwrap_or_else(|| tools::home().join(".cache"))
}

/// Where Hugging Face's downloads go.
fn hub_dir() -> PathBuf {
    env_dir("HF_HUB_CACHE").or_else(|| env_dir("HF_HOME").map(|h| h.join("hub"))).unwrap_or_else(|| cache_dir().join("huggingface").join("hub"))
}

fn torch_checkpoints() -> PathBuf {
    env_dir("TORCH_HOME").unwrap_or_else(|| cache_dir().join("torch")).join("hub").join("checkpoints")
}

fn places(tool: &str, model: &str) -> Vec<PathBuf> {
    let hub = |repo: &str| hub_dir().join(format!("models--{repo}")).join("snapshots");
    match tool {
        "demucs" => {
            let repo = match model {
                "htdemucs" => "HTDemucs",
                "htdemucs_ft" => "HTDemucs-ft",
                "htdemucs_6s" => "HTDemucs-6s",
                _ => "Demucs-mdx_extra",
            };
            vec![hub(&format!("adefossez--{repo}"))]
        }
        "karaoke" => vec![tools::data_dir().join("separator-models").join(model)],
        "whisper" => {
            let file = if model == "turbo" { "large-v3-turbo" } else { model };
            vec![cache_dir().join("whisper").join(format!("{file}.pt"))]
        }
        "whisperx" if model == "turbo" => vec![hub("mobiuslabsgmbh--faster-whisper-large-v3-turbo")],
        "whisperx" => vec![hub(&format!("Systran--faster-whisper-{model}"))],
        _ => vec![],
    }
}

/// Bytes of a file, or of everything in a folder (the links count as what they point to).
fn size_of(p: &Path, depth: u8) -> u64 {
    match std::fs::metadata(p) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() && depth > 0 => std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| size_of(&e.path(), depth - 1)).sum()).unwrap_or(0),
        _ => 0,
    }
}

/// The older versions of Demucs keep their models as loose files of PyTorch.
fn checkpoints_size(dir: &Path, model: &str) -> u64 {
    let parts: &[&str] = match model {
        "htdemucs" => &["955717e8"],
        "htdemucs_ft" => &["f7e0c4bc", "d12395a8", "92cfc3b6", "04573f0d"],
        "htdemucs_6s" => &["5c90dfd2"],
        "mdx_extra" => &["e51eebcc", "a1d90b5c", "5d2d6c55", "cfa93e08"],
        _ => return 0,
    };
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.ends_with(".th") && parts.iter().any(|p| n.starts_with(p))
        })
        .map(|e| size_of(&e.path(), 1))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_well_it_fits() {
        let m = Memory { vram: Some(10.0), ram: Some(15.5) };
        assert_eq!(fits_card(4.0, m), Some(Fit::Yes));
        assert_eq!(fits_card(10.0, m), Some(Fit::Tight));
        assert_eq!(fits_card(10.0, Memory { vram: Some(8.0), ram: None }), Some(Fit::No));
        assert_eq!(fits_computer(10.0, m), Some(Fit::Tight));
        assert_eq!(fits_computer(3.0, m), Some(Fit::Yes));
        // not known: nothing is said
        assert_eq!(fits_card(4.0, Memory::default()), None);
    }

    #[test]
    fn half_a_download_does_not_count() {
        let dir = std::env::temp_dir().join(format!("ust_models_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let snap = dir.join("abc");
        std::fs::create_dir_all(&snap).unwrap();
        std::fs::write(snap.join("model.bin"), vec![0u8; 3000]).unwrap();
        std::fs::write(snap.join("config.json"), vec![0u8; 50]).unwrap();
        assert_eq!(size_of(&dir, 3), 3050);
        assert_eq!(size_of(&dir.join("none"), 3), 0);
        std::fs::write(dir.join("f7e0c4bc-ba3fe64a.th"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.join("955717e8-8726e21a.th"), vec![0u8; 7]).unwrap();
        assert_eq!(checkpoints_size(&dir, "htdemucs_ft"), 10);
        assert_eq!(checkpoints_size(&dir, "htdemucs"), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
