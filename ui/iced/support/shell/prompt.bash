__weft_input_prompt() {
    local code=$?
    if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]]; then
        if [[ -z ${__weft_last_ps1+x} || $PS1 != "$__weft_last_ps1" ]]; then
            __weft_original_ps1=$PS1
        fi
        __weft_last_ps1="$WEFT_PROMPT_SYMBOL "
        PS1=$__weft_last_ps1
        local title=${PWD##*/}
        [ -n "$title" ] || title=/
        printf '\033]0;%s\007' "$title"
    elif [[ -n ${__weft_last_ps1+x} ]]; then
        if [[ $PS1 = "$__weft_last_ps1" ]]; then PS1=$__weft_original_ps1; fi
        unset __weft_last_ps1
    fi
    return "$code"
}

case "$(declare -p PROMPT_COMMAND 2>/dev/null)" in
    'declare -a'*) PROMPT_COMMAND+=(__weft_input_prompt) ;;
    *) PROMPT_COMMAND="${PROMPT_COMMAND:+$PROMPT_COMMAND$'\n'}__weft_input_prompt" ;;
esac

__weft_refresh_listing

if [[ -n ${WEFT_REDRAW_READY-} && $- == *i* ]]; then
    __weft_redraw() {
        [[ -z $READLINE_LINE ]] || return
        __weft_read_options
        __weft_refresh_listing
        __weft_input_prompt
        __weft_prompt_context
    }
    if ! (bind -p; bind -s; bind -X) 2>/dev/null | grep -Fq '"\e[24;5~"'; then
        bind -x '"\e[24;5~":__weft_redraw' && : > "$WEFT_REDRAW_READY"
    fi
    unset WEFT_REDRAW_READY
fi
