__weft_input_prompt() {
    if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]]; then
        if [[ -z ${__weft_last_prompt+x} || $PROMPT != "$__weft_last_prompt" ]]; then
            __weft_original_prompt=$PROMPT
        fi
        if [[ -z ${__weft_last_prompt+x} || -n $RPROMPT ]]; then
            __weft_original_rprompt=$RPROMPT
        fi
        __weft_last_prompt="$WEFT_PROMPT_SYMBOL "
        PROMPT=$__weft_last_prompt
        RPROMPT=''
        local title=${PWD##*/}
        [[ -n $title ]] || title=/
        printf '\033]0;%s\007' "$title"
    elif [[ -n ${__weft_last_prompt+x} ]]; then
        [[ $PROMPT != "$__weft_last_prompt" ]] || PROMPT=$__weft_original_prompt
        [[ -n $RPROMPT ]] || RPROMPT=$__weft_original_rprompt
        unset __weft_last_prompt
    fi
}

add-zsh-hook precmd __weft_input_prompt

# Powerlevel10k can redraw asynchronously. Re-assert Weft's input symbol
# without tearing down the user's theme, so it can be restored later.
__weft_refresh_input_prompt() {
    if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]] &&
       [[ $PROMPT != "$WEFT_PROMPT_SYMBOL " || -n $RPROMPT ]]; then
        __weft_input_prompt
        zle .reset-prompt
    fi
}
autoload -Uz add-zle-hook-widget
add-zle-hook-widget line-pre-redraw __weft_refresh_input_prompt
__weft_refresh_listing

if [[ -n $WEFT_REDRAW_READY && -o interactive ]]; then
    __weft_redraw() {
        [[ -z $BUFFER && -z $PREBUFFER ]] || return
        __weft_read_options
        __weft_refresh_listing
        __weft_input_prompt
        zle -I
        __weft_prompt_context
        zle reset-prompt
    }
    if [[ $(bindkey '^[[24;5~') == *undefined-key ]]; then
        zle -N __weft_redraw && bindkey '^[[24;5~' __weft_redraw && : > "$WEFT_REDRAW_READY"
    fi
    unset WEFT_REDRAW_READY
fi
