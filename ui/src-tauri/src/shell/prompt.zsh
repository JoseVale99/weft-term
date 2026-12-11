if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]]; then
    # Powerlevel10k can redraw the prompt asynchronously after precmd.
    if (( $+functions[prompt_powerlevel9k_teardown] )); then
        prompt_powerlevel9k_teardown
    fi

    __weft_input_prompt() {
        PROMPT="$WEFT_PROMPT_SYMBOL "
        RPROMPT=''
        # Short, clean route as the tab title; this precmd hook runs after the
        # user's own hooks, so themed titles like `dir%` get replaced.
        local title=${PWD##*/}
        [ -n "$title" ] || title=/
        print -Pn "\e]0;$title\a"
    }

    add-zsh-hook precmd __weft_input_prompt

    __weft_refresh_input_prompt() {
        if [[ $PROMPT != "$WEFT_PROMPT_SYMBOL " || -n $RPROMPT ]]; then
            __weft_input_prompt
            zle .reset-prompt
        fi
    }
    autoload -Uz add-zle-hook-widget
    add-zle-hook-widget line-pre-redraw __weft_refresh_input_prompt
fi
