# Weft shell integration for zsh.
#
#   echo 'source /ruta/a/weft.zsh' >> ~/.zshrc
#
# Emits OSC 133;A (prompt starts), 133;B (prompt ends), 133;C (command runs),
# 133;D;<code> (command finished) and OSC 7 (cwd). See shell/weft.bash for the
# protocol notes. Delete the source line to revert.

__weft_precmd() {
    local code=$?
    printf '\033]133;D;%s\007' "$code"
    # In zsh parameter patterns a bare `%` anchors at the end of the string,
    # so a bracket class is the portable way to match a literal percent.
    local directory=${PWD//[%]/%25}
    directory=${directory//;/%3B}
    directory=${directory//$'\e'/%1B}
    directory=${directory//$'\a'/%07}
    printf '\033]7;file://%s%s\007' "${HOST:-localhost}" "$directory"
    printf '\033]133;A\007'
    if (( $+functions[__weft_read_options] )); then
        __weft_read_options
        __weft_refresh_listing
    fi
    if (( $+functions[__weft_prompt_context] )); then __weft_prompt_context; fi
}

__weft_preexec() {
    # zsh cannot mark the end of the prompt, so B and C are emitted together
    # right before the command runs.
    local command=$1
    command=${command//\\/\\\\}
    command=${command//;/\\x3b}
    command=${command// /\\x20}
    command=${command//$'\t'/\\x09}
    command=${command//$'\n'/\\x0a}
    command=${command//$'\r'/\\x0d}
    command=${command//$'\e'/\\x1b}
    command=${command//$'\a'/\\x07}
    printf '\033]133;B\007\033]633;E;%s\007\033]133;C\007' "$command"
}

autoload -Uz add-zsh-hook
add-zsh-hook precmd __weft_precmd
add-zsh-hook preexec __weft_preexec
