function __weft_long_listing
    command ls -q $argv | awk '
        /^[d-][rwxstST-]/ { print (substr($0, 1, 1) == "d" ? "📁 " : "📄 ") $0; next }
        /^[lbcps][rwxstST-]/ { print "↳ " $0; next }
        { print }
    '
    return $pipestatus[1]
end

function __weft_short_listing
    command ls -1qF $argv | awk '
        /^$/ { print; next }
        /:$/ { print; next }
        /\/$/ { print "📁 " $0; next }
        { print "📄 " $0 }
    '
    return $pipestatus[1]
end

# Mirror of listing.sh: decorate bare ls, common short option clusters, and
# explicit paths. Multi-column layouts and redirected stdout stay plain.
function ls
    if not isatty stdout
        command ls $argv
        return
    end
    set -l long 0
    set -l multi 0
    set -l dashdash 0
    for arg in $argv
        if test $dashdash -eq 1
            continue
        end
        switch "$arg"
            case '--'
                set dashdash 1
            case '--format=long' '--format=verbose'
                set long 1
            case '--format=*'
                set multi 1
            case '-'
            case '-*'
                if not string match -q -- '--*' "$arg"
                    if string match -q -- '*l*' "$arg"
                        set long 1
                    end
                    if string match -q -- '*[Cmx]*' "$arg"
                        set multi 1
                    end
                end
        end
    end
    if test $long -eq 1
        __weft_long_listing $argv
        return $status
    end
    if test $multi -eq 0
        __weft_short_listing $argv
        return $status
    end
    command ls $argv
end

function ll
    ls -la $argv
end
