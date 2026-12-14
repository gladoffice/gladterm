-- Edit these lists, then click Reload in the view. Nothing runs in the shell.
local git = {
    "git status --short --branch",
    "git diff --stat",
    "git diff --cached",
    "git log -8 --oneline --decorate",
}
local rust = {
    "cargo check --workspace",
    "cargo test --workspace",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo fmt --all -- --check",
}
local show_rust = false

function view(event)
    if event.id == "switch" then show_rust = not show_rust end
    local rows = {
        { kind = "heading", text = show_rust and "Rust checks" or "Git review" },
        { kind = "text", text = "Copy a command, then paste it where you need it." },
        { kind = "button", id = "switch", text = show_rust and "Show Git commands" or "Show Rust checks" },
    }
    for _, command in ipairs(show_rust and rust or git) do
        table.insert(rows, { kind = "copy", text = command })
    end
    table.insert(rows, { kind = "heading", text = "Local project" })
    table.insert(rows, { kind = "copy", text = event.root })
    return rows
end
