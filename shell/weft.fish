# Weft shell integration for fish (>= 3.1).
#
#   echo 'source /ruta/a/weft.fish' >> ~/.config/fish/config.fish
#
# Emits OSC 133 A/B/C/D and OSC 7. Delete the source line to revert.

function __weft_prompt_start --on-event fish_prompt
    printf '\e]133;A\a'
    if functions -q __weft_read_options
        __weft_read_options
        __weft_refresh_listing
    end
    if functions -q __weft_prompt_context
        __weft_prompt_context
    end
end

function __weft_preexec --on-event fish_preexec
    set -l command (string replace -a '\\' '\\\\' -- "$argv[1]" | string collect)
    set command (string replace -a ';' '\x3b' -- "$command" | string collect)
    set command (string replace -a ' ' '\x20' -- "$command" | string collect)
    set command (string replace -a \t '\x09' -- "$command" | string collect)
    set command (string replace -a \n '\x0a' -- "$command" | string collect)
    set command (string replace -a \r '\x0d' -- "$command" | string collect)
    set command (string replace -a \e '\x1b' -- "$command" | string collect)
    set command (string replace -a \a '\x07' -- "$command" | string collect)
    printf '\e]133;B\a\e]633;E;%s\a\e]133;C\a' "$command"
end

function __weft_postexec --on-event fish_postexec
    printf '\e]133;D;%s\a' $status
end

function __weft_cwd --on-variable PWD
    set -l directory (string replace -a '%' '%25' -- "$PWD" | string collect)
    set directory (string replace -a ';' '%3B' -- "$directory" | string collect)
    set directory (string replace -a \e '%1B' -- "$directory" | string collect)
    set directory (string replace -a \a '%07' -- "$directory" | string collect)
    printf '\e]7;file://%s%s\a' (hostname) "$directory"
end

__weft_cwd
