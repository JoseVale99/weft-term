__weft_long_listing() (
    set -o pipefail
    command ls -laq "$@" | awk '
        /^[d-][rwxstST-]/ { print (substr($0, 1, 1) == "d" ? "▸ " : "▪ ") $0; next }
        /^[lbcps][rwxstST-]/ { print "↳ " $0; next }
        { print }
    '
)

__weft_ls() {
    if [ -t 1 ]; then
        case "${1-}" in
            -la|-al) shift; __weft_long_listing "$@"; return ;;
            "") command ls -1qF | awk '/\/$/ { print "▸ " $0; next } { print "▪ " $0 }'; return ;;
        esac
    fi
    command ls "$@"
}

alias ls=__weft_ls
alias ll='__weft_ls -la'
