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

# Copy the user's (possibly autoloaded) functions before wrapping them.
functions -c fish_prompt __weft_original_prompt
functions -q fish_right_prompt; and functions -c fish_right_prompt __weft_original_right_prompt
functions -q fish_mode_prompt; and functions -c fish_mode_prompt __weft_original_mode_prompt

function fish_prompt
    set -l previous $status
    if test "$WEFT_TERMINAL_CONTEXT" != 1
        if functions -q __weft_original_prompt
            __weft_return_status $previous
            __weft_original_prompt
        end
        return
    end
    set -l title (string split -r -m1 / -- $PWD)[-1]
    if test -z "$title"
        set title /
    end
    printf '\e]0;%s\a' "$title"
    printf '%s ' "$WEFT_PROMPT_SYMBOL"
end

function __weft_return_status
    return $argv[1]
end

function fish_right_prompt
    set -l previous $status
    if test "$WEFT_TERMINAL_CONTEXT" != 1; and functions -q __weft_original_right_prompt
        __weft_return_status $previous
        __weft_original_right_prompt
    end
end

function fish_mode_prompt
    if test "$WEFT_TERMINAL_CONTEXT" != 1; and functions -q __weft_original_mode_prompt
        __weft_original_mode_prompt
    end
end

if set -q WEFT_REDRAW_READY; and status is-interactive
    function __weft_redraw
        test -z (commandline | string collect); or return
        __weft_read_options
        __weft_refresh_listing
        commandline -f repaint
    end
    if not bind \e\[24\;5\~ >/dev/null 2>&1
        bind \e\[24\;5\~ __weft_redraw; and printf ready > "$WEFT_REDRAW_READY"
    end
    set -e WEFT_REDRAW_READY
end
