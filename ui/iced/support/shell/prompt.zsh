# Powerlevel10k owns asynchronous ZLE redraws, so assigning PROMPT alone
# cannot reliably take over. Suspend only this theme while Weft owns the
# Linux prompt, and bring it back when the native prompt is selected.
__weft_sync_linux_zsh_theme() {
    [[ $OSTYPE == linux* ]] || return 0
    if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]]; then
        if [[ -z ${__weft_p10k_suspended-} && ${__p9k_enabled-} = 1 ]] &&
            (( $+functions[prompt_powerlevel9k_teardown] && $+functions[prompt_powerlevel9k_setup] )); then
            prompt_powerlevel9k_teardown
            __weft_p10k_suspended=1
        fi
    elif [[ -n ${__weft_p10k_suspended-} ]]; then
        unset __weft_p10k_suspended
        prompt_powerlevel9k_setup
        # The precmd hook list for this prompt was already snapshotted.
        # Initialize the restored theme now instead of showing Zsh defaults
        # until the following command. Older themes can use their next hook.
        if (( $+functions[_p9k_precmd_first] && $+functions[_p9k_precmd] )); then
            { _p9k_precmd_first; _p9k_precmd; } >/dev/null
        fi
    fi
    return 0
}

__weft_input_prompt() {
    __weft_sync_linux_zsh_theme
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

if [[ $OSTYPE == linux* ]]; then
    __weft_read_options
    __weft_sync_linux_zsh_theme
fi
add-zsh-hook precmd __weft_input_prompt

# Keep Weft's input symbol when another redraw changes it.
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
