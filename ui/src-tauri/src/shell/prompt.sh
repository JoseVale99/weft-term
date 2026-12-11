__weft_prompt_context() {
    [ "${WEFT_TERMINAL_CONTEXT-}" = 1 ] || return 0
    local directory=${PWD/#"$HOME"/\~} branch
    local -a segments=()
    if [ "${WEFT_PROMPT_USER-}" = 1 ]; then
        segments+=("$(printf '\033[36m%s\033[0m' "$(id -un | LC_ALL=C tr -d '[:cntrl:]')")")
    fi
    if [ "${WEFT_PROMPT_HOST-}" = 1 ]; then
        segments+=("$(printf '\033[36m%s\033[0m' "$(hostname 2>/dev/null | LC_ALL=C tr -d '[:cntrl:]')")")
    fi
    if [ "${WEFT_PROMPT_HIDE_DIRECTORY-}" != 1 ]; then
        segments+=("$(printf '\033[36m▸ %s\033[0m' "$(printf '%s' "$directory" | LC_ALL=C tr -d '[:cntrl:]')")")
    fi
    if [ "${WEFT_PROMPT_HIDE_GIT-}" != 1 ]; then
        branch=$(command git symbolic-ref --quiet --short HEAD 2>/dev/null) || branch=
        if [ -n "$branch" ]; then
            segments+=("$(printf '\033[32m⑂ %s\033[0m' "$branch")")
        fi
    fi
    if [ "${WEFT_PROMPT_TIME-}" = 1 ]; then
        segments+=("$(date '+%H:%M')")
    fi
    if [ "${WEFT_PROMPT_NODE-}" = 1 ] && command -v node >/dev/null 2>&1; then
        node_version=$(command node --version 2>/dev/null | LC_ALL=C tr -d '[:cntrl:]')
        if [ -n "$node_version" ]; then
            segments+=("Node $node_version")
        fi
    fi
    if [ "${#segments[@]}" -gt 0 ]; then
        printf '%s  ' "${segments[@]}"
        printf '\n'
    fi
}
