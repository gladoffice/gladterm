-- From a local GladTerm pane, pass one or more absolute project directories:
-- ./gladterm lua examples/project.lua "$HOME/Web app" "$HOME/API"
-- Each gets a tab with two shells. Start in the first project's left shell.
local g = gladterm
local usage = 'Pass absolute directories, e.g. gladterm lua examples/project.lua "$PWD"'
assert(arg[1], usage)
for _, cwd in ipairs(arg) do
    assert(cwd:sub(1, 1) == "/", usage)
end

local first
for _, cwd in ipairs(arg) do
    local left = g.spawn({ cwd = cwd })
    first = first or left.pane
    g.set_tab_title(cwd:match("([^/]+)/*$") or "/")
    g.split_pane({ direction = "right", cwd = cwd })
    g.perform("pane.balance")
end
g.activate_pane(first)
