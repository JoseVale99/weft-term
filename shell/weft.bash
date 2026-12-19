# Weft shell integration for bash (>= 4.4).
#
#   echo 'source /ruta/a/weft.bash' >> ~/.bashrc
#
# Emits the semantic-prompt markers Weft uses to cut the session into blocks:
#   OSC 133;A  prompt starts      OSC 133;C  command runs (output starts)
#   OSC 133;B  prompt ends        OSC 133;D;<code>  command finished
# plus OSC 7 with the current working directory.
#
# These are the same markers iTerm2 and VS Code use; Weft does not scrape the
# prompt text. Removing this file from ~/.bashrc fully reverts the behaviour.

__weft_prompt_command() {
    local code=$?
    __weft_prompt_history=$HISTCMD
    # `D` for the previous command, with its real exit code. On the very first
    # prompt Weft ignores the stray report instead of inventing a block.
    printf '\033]133;D;%s\007' "$code"
    local directory=${PWD//[%]/%25}
    directory=${directory//;/%3B}
    directory=${directory//$'\e'/%1B}
    directory=${directory//$'\a'/%07}
    printf '\033]7;file://%s%s\007' "${HOSTNAME:-localhost}" "$directory"
    printf '\033]133;A\007'
    if declare -F __weft_read_options >/dev/null; then
        __weft_read_options
        __weft_refresh_listing
    fi
    if declare -F __weft_prompt_context >/dev/null; then __weft_prompt_context; fi
    return "$code"
}

# Keep any existing PROMPT_COMMAND, but never install ourselves twice.
case "$(declare -p PROMPT_COMMAND 2>/dev/null)" in
    'declare -a'*)
        case " ${PROMPT_COMMAND[*]} " in
            *' __weft_prompt_command '*) ;;
            *) PROMPT_COMMAND=(__weft_prompt_command "${PROMPT_COMMAND[@]}") ;;
        esac
        ;;
    *)
        case "${PROMPT_COMMAND-}" in
            *__weft_prompt_command*) ;;
            "") PROMPT_COMMAND='__weft_prompt_command' ;;
            *) PROMPT_COMMAND="__weft_prompt_command;${PROMPT_COMMAND}" ;;
        esac
        ;;
esac

__weft_preexec() {
    printf '\033]133;B\007'
    # Commands omitted by Bash history must not reuse the previous command.
    if [[ ${HISTCMD-} != "${__weft_prompt_history-}" ]]; then
        local line
        line=$(HISTTIMEFORMAT= builtin history 1)
        if [[ $line =~ ^[[:blank:]]*[[:digit:]]+[\ *]\ (.*)$ ]]; then
            line=${BASH_REMATCH[1]}
            line=${line//\\/\\\\}
            line=${line//;/\\x3b}
            line=${line// /\\x20}
            line=${line//$'\t'/\\x09}
            line=${line//$'\n'/\\x0a}
            line=${line//$'\r'/\\x0d}
            line=${line//$'\e'/\\x1b}
            line=${line//$'\a'/\\x07}
            printf '\033]633;E;%s\007' "$line"
        fi
    fi
    printf '\033]133;C\007'
}

# PS0 is expanded after Bash has read the complete command and before it runs.
# Retain any existing prompt expansion. Re-sourcing must not duplicate markers.
case "${PS0-}" in
    *'$( __weft_preexec )'*) ;;
    *) PS0="${PS0-}"'$( __weft_preexec )' ;;
esac
