-- Run with ./gladterm lua examples/window.lua "$PWD" from an open GladTerm pane.
-- Pass a directory as arg[1] or inherit the active session's launch directory.
local g = gladterm
local workspace = g.spawn({ cwd = arg[1] })
g.set_tab_title("Development")
g.split_pane({ direction = "right", cwd = arg[1] })
g.split_pane({ direction = "down", cwd = arg[1] })
g.perform("pane.balance")
g.activate_pane(workspace.pane)
