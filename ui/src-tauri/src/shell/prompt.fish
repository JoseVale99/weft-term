function __weft_prompt_context
    if test "$WEFT_TERMINAL_CONTEXT" != 1
        return
    end
    set -l segments
    if test "$WEFT_PROMPT_USER" = 1
        set -a segments (printf '\e[36m%s\e[0m' (id -un | string replace -ra '[[:cntrl:]]' ''))
    end
    if test "$WEFT_PROMPT_HOST" = 1
        set -a segments (printf '\e[36m%s\e[0m' (hostname | string replace -ra '[[:cntrl:]]' ''))
    end
    if test "$WEFT_PROMPT_HIDE_DIRECTORY" != 1
        set -l directory (string replace -ra '[[:cntrl:]]' '' -- "$PWD" | string collect)
        set -a segments (printf '\e[36m▸ %s\e[0m' "$directory")
    end
    if test "$WEFT_PROMPT_HIDE_GIT" != 1
        set -l branch (command git symbolic-ref --quiet --short HEAD 2>/dev/null)
        if test -n "$branch"
            set -a segments (printf '\e[32m⑂ %s\e[0m' "$branch")
        end
    end
    if test "$WEFT_PROMPT_TIME" = 1
        set -a segments (date '+%H:%M')
    end
    if test "$WEFT_PROMPT_NODE" = 1; and command -sq node
        set -l node_version (command node --version 2>/dev/null | string replace -ra '[[:cntrl:]]' '')
        if test -n "$node_version"
            set -a segments "Node $node_version"
        end
    end
    if set -q segments[1]
        string join '  ' -- $segments
    end
end

if test "$WEFT_TERMINAL_CONTEXT" = 1
    function fish_prompt
        # Short, clean route as the tab title.
        set -l title (string split -r -m1 / -- $PWD)[-1]
        if test -z "$title"
            set title /
        end
        printf '\e]0;%s\a' "$title"
        printf '%s ' "$WEFT_PROMPT_SYMBOL"
    end

    function fish_right_prompt
    end

    function fish_mode_prompt
    end
end
