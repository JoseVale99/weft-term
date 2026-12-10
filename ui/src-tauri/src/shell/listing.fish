function ls
    if isatty stdout
        switch "$argv[1]"
            case -la -al
                command ls -laq $argv[2..] | awk '
                    /^[d-][rwxstST-]/ { print (substr($0, 1, 1) == "d" ? "▸ " : "▪ ") $0; next }
                    /^[lbcps][rwxstST-]/ { print "↳ " $0; next }
                    { print }
                '
                return $pipestatus[1]
            case ''
                command ls -1qF | awk '/\/$/ { print "▸ " $0; next } { print "▪ " $0 }'
                return $pipestatus[1]
        end
    end
    command ls $argv
end

function ll
    ls -la $argv
end
