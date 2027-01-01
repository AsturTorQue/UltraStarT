#!/usr/bin/env bash
# huellas.sh <folder>: SHA-256 of every file to download of a version. Writes in that folder
# SHA256SUMS.txt (for «sha256sum -c») and notas.md, the text for the page of the version, which
# also explains the warning Windows shows for programs that aren't signed.
set -euo pipefail
cd "$1"
shopt -s nullglob
files=(*.AppImage *.dmg *.zip)
if [ ${#files[@]} -eq 0 ]; then
  echo "::error::No hay archivos en «$1»"
  exit 1
fi
sha256sum -- "${files[@]}" > SHA256SUMS.txt
cat SHA256SUMS.txt

url="https://github.com/${GITHUB_REPOSITORY:-AsturTorQue/UltraStarT}/blob/main"
{
  echo "### ¿Windows avisa al abrirla? · Does Windows warn you?"
  echo
  echo "«Windows protegió su PC» sale porque la app no lleva una firma de pago, no porque se haya encontrado un virus. Para seguir: **Más información → Ejecutar de todas formas**. [Por qué sale y cómo comprobar tu descarga]($url/README.es.md#windows-avisa-al-abrirla)."
  echo
  echo "«Windows protected your PC» appears because the app has no paid signature, not because a virus was found. To go on: **More info → Run anyway**. [Why it appears and how to check your download]($url/README.md#windows-warns-you-when-opening-it)."
  echo
  echo "### SHA-256"
  echo
  echo "| Archivo · File | SHA-256 |"
  echo "|---|---|"
  while read -r sum name; do
    echo "| \`${name#\*}\` | \`$sum\` |"
  done < SHA256SUMS.txt
} > notas.md
