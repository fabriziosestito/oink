# Shared helper for the 3DS texture scripts. tex3ds rejects pictures wider
# or taller than 1024 px, the GPU texture limit, with only "Invalid width"
# or "Invalid height". This helper reads each PNG size, scales oversized
# pictures down to fit when ImageMagick is available, and reports the file
# and its size when a conversion fails.
TEX3DS_LIMIT=1024

# Reads width and height from the PNG IHDR chunk into PNG_W and PNG_H.
png_size() {
    _png_path=$1
    set -- $(od -An -tu1 -j16 -N8 -- "$_png_path" 2>/dev/null)
    [ "$#" -eq 8 ] || return 1
    PNG_W=$(( $1 * 16777216 + $2 * 65536 + $3 * 256 + $4 ))
    PNG_H=$(( $5 * 16777216 + $6 * 65536 + $7 * 256 + $8 ))
}

tex3ds_convert() {
    _src=$1
    _out=$2
    if ! png_size "$_src"; then
        echo "$_src: cannot read PNG dimensions" >&2
        exit 1
    fi
    _w=$PNG_W
    _h=$PNG_H
    _input=$_src
    _tmpdir=
    if [ "$_w" -gt "$TEX3DS_LIMIT" ] || [ "$_h" -gt "$TEX3DS_LIMIT" ]; then
        if command -v magick >/dev/null 2>&1; then
            _im=magick
        elif command -v convert >/dev/null 2>&1; then
            _im=convert
        else
            echo "$_src: ${_w}x${_h} exceeds the ${TEX3DS_LIMIT} px texture limit (install imagemagick to resize)" >&2
            exit 1
        fi
        _tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/oink-tex3ds.XXXXXX")
        _input="$_tmpdir/picture.png"
        if ! "$_im" "$_src" -resize "${TEX3DS_LIMIT}x${TEX3DS_LIMIT}>" "$_input"; then
            rm -rf "$_tmpdir"
            echo "$_src: failed to resize ${_w}x${_h} picture to the ${TEX3DS_LIMIT} px texture limit" >&2
            exit 1
        fi
    fi
    if ! tex3ds -f rgba5551 -o "$_out" "$_input"; then
        if [ -n "$_tmpdir" ]; then rm -rf "$_tmpdir"; fi
        echo "$_src: tex3ds failed for ${_w}x${_h} picture" >&2
        exit 1
    fi
    if [ -n "$_tmpdir" ]; then rm -rf "$_tmpdir"; fi
}
