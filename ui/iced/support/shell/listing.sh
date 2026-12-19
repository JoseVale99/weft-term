__weft_long_listing() (
    set -o pipefail
    command ls -q "$@" | awk '
        /^[d-][rwxstST-]/ { print (substr($0, 1, 1) == "d" ? "📁 " : "📄 ") $0; next }
        /^[lbcps][rwxstST-]/ { print "↳ " $0; next }
        { print }
    '
)

__weft_short_listing() (
    set -o pipefail
    command ls -1qF "$@" | awk '
        /^$/ { print; next }
        /:$/ { print; next }
        /\/$/ { print "📁 " $0; next }
        { print "📄 " $0 }
    '
)

# Decorate ls output with folder/file icons for the usual invocations:
# bare ls, common short option clusters, and explicit paths. Anything that
# forces a multi-column layout, or a pipeline that redirects stdout, falls
# through to the real ls untouched.
__weft_ls() {
    if [ ! -t 1 ]; then
        command ls "$@"
        return
    fi
    local long=0 multi=0 dashdash=0 arg
    for arg in "$@"; do
        if [ "$dashdash" = 1 ]; then
            continue
        fi
        case "$arg" in
            --) dashdash=1 ;;
            --format=long | --format=verbose) long=1 ;;
            --format=*) multi=1 ;;
            -) ;;
            -[!-]*)
                case "${arg#-}" in
                    *l*) long=1 ;;
                esac
                case "${arg#-}" in
                    *[Cmx]*) multi=1 ;;
                esac
                ;;
        esac
    done
    if [ "$long" = 1 ]; then
        __weft_long_listing "$@"
    elif [ "$multi" = 0 ]; then
        __weft_short_listing "$@"
    else
        command ls "$@"
    fi
}

__weft_refresh_listing() {
    if [[ ${WEFT_LISTING_ICONS-} = 1 ]]; then
        [[ -z ${__weft_listing_active-} ]] || return 0
        if [[ -n ${ZSH_VERSION-} ]]; then
            __weft_user_ls=$(builtin alias -L ls 2>/dev/null)
            __weft_user_ll=$(builtin alias -L ll 2>/dev/null)
        else
            __weft_user_ls=$(builtin alias ls 2>/dev/null)
            __weft_user_ll=$(builtin alias ll 2>/dev/null)
        fi
        builtin alias ls=__weft_ls
        builtin alias ll='__weft_ls -la'
        __weft_listing_active=1
    elif [[ -n ${__weft_listing_active-} ]]; then
        builtin unalias ls ll 2>/dev/null
        # These are exact, shell-quoted definitions from the alias builtin;
        # no contents from the runtime settings file are evaluated.
        [[ -z $__weft_user_ls ]] || builtin eval "$__weft_user_ls"
        [[ -z $__weft_user_ll ]] || builtin eval "$__weft_user_ll"
        unset __weft_listing_active
    fi
}
