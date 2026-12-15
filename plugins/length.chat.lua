-- Local Chat starter. Read a line using Readline, print its length, repeat.
-- Nothing typed is evaluated as a command or stored in the event file.
chat = { title = "Text length", program = "bash", prompt = "Text> " }

function launch(ctx)
    return {
        argv = { "/bin/bash", "--noprofile", "--norc", "-c", [[
            n=0
            printf '{"event":"ready"}\n' >> "$LOG"
            while IFS= read -e -r -p 'Text> ' text; do
                ((++n))
                printf '%s characters\n' "${#text}"
                printf '{"event":"input"}\n{"event":"length","n":%d,"size":%d}\n{"event":"ready"}\n' \
                    "$n" "${#text}" >> "$LOG"
            done
        ]] },
        env = { LOG = ctx.events }
    }
end

function handle(row)
    if row.event == "ready" then return { session = "local", type = "idle" } end
    if row.event == "input" then return { session = "local", type = "submitted" } end
    assert(row.event == "length", "Unknown input record")
    return {
        session = "local", type = "message", id = tostring(row.n),
        text = string.format("Your message has **%d** characters.", row.size)
    }
end
