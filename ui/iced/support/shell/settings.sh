# Read the fixed, data-only snapshot. Never source the preferences file.
__weft_read_options() {
    local flags
    [[ -n ${WEFT_SHELL_OPTIONS-} ]] || return 0
    IFS= read -r flags 2>/dev/null < "$WEFT_SHELL_OPTIONS" || return 0
    case "$flags" in
        [01][01][01][01][01][01][01][01][012]) ;;
        *) return 0 ;;
    esac
    WEFT_TERMINAL_CONTEXT=${flags:0:1}
    WEFT_LISTING_ICONS=${flags:1:1}
    WEFT_PROMPT_USER=${flags:2:1}
    WEFT_PROMPT_HOST=${flags:3:1}
    WEFT_PROMPT_TIME=${flags:4:1}
    WEFT_PROMPT_NODE=${flags:5:1}
    WEFT_PROMPT_HIDE_DIRECTORY=${flags:6:1}
    WEFT_PROMPT_HIDE_GIT=${flags:7:1}
    case "${flags:8:1}" in
        0) WEFT_PROMPT_SYMBOL='>' ;;
        1) WEFT_PROMPT_SYMBOL='$' ;;
        2) WEFT_PROMPT_SYMBOL=':' ;;
    esac
}
