if [[ ${WEFT_TERMINAL_CONTEXT-} = 1 ]]; then
    __weft_input_prompt() {
        PS1="$WEFT_PROMPT_SYMBOL "
    }

    case "$(declare -p PROMPT_COMMAND 2>/dev/null)" in
        'declare -a'*) PROMPT_COMMAND+=(__weft_input_prompt) ;;
        *) PROMPT_COMMAND="${PROMPT_COMMAND:+$PROMPT_COMMAND$'\n'}__weft_input_prompt" ;;
    esac
fi
