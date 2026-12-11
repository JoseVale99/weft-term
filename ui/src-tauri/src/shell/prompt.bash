if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]]; then
    __weft_input_prompt() {
        PS1="$WEFT_PROMPT_SYMBOL "
        # Keep the tab title a short, clean route: this hook runs after the
        # user's PROMPT_COMMAND, so it replaces themed titles like `dir%`.
        local title=${PWD##*/}
        [ -n "$title" ] || title=/
        printf '\033]0;%s\007' "$title"
    }

    case "$(declare -p PROMPT_COMMAND 2>/dev/null)" in
        'declare -a'*) PROMPT_COMMAND+=(__weft_input_prompt) ;;
        *) PROMPT_COMMAND="${PROMPT_COMMAND:+$PROMPT_COMMAND$'\n'}__weft_input_prompt" ;;
    esac
fi
