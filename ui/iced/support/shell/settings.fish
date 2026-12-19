function __weft_read_options
    test -n "$WEFT_SHELL_OPTIONS"; and test -r "$WEFT_SHELL_OPTIONS"; or return
    read -l flags < "$WEFT_SHELL_OPTIONS"; or return
    string match -rq '^[01]{8}[012]$' -- "$flags"; or return
    set -g WEFT_TERMINAL_CONTEXT (string sub -s 1 -l 1 -- "$flags")
    set -g WEFT_LISTING_ICONS (string sub -s 2 -l 1 -- "$flags")
    set -g WEFT_PROMPT_USER (string sub -s 3 -l 1 -- "$flags")
    set -g WEFT_PROMPT_HOST (string sub -s 4 -l 1 -- "$flags")
    set -g WEFT_PROMPT_TIME (string sub -s 5 -l 1 -- "$flags")
    set -g WEFT_PROMPT_NODE (string sub -s 6 -l 1 -- "$flags")
    set -g WEFT_PROMPT_HIDE_DIRECTORY (string sub -s 7 -l 1 -- "$flags")
    set -g WEFT_PROMPT_HIDE_GIT (string sub -s 8 -l 1 -- "$flags")
    switch (string sub -s 9 -- "$flags")
        case 0
            set -g WEFT_PROMPT_SYMBOL '>'
        case 1
            set -g WEFT_PROMPT_SYMBOL '$'
        case 2
            set -g WEFT_PROMPT_SYMBOL ':'
    end
end
