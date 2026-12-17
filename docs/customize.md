# Customize GladTerm Daily on Linux

Open [GladTerm Daily](daily.md) and use a local shell. Start each example in the
GladTerm source directory, where you can see `examples/` and `plugins/`. If
your shell can't find `gladterm-daily`, use `~/.local/bin/gladterm-daily`.
The checkout's `./gladterm` uses a separate profile. Only run scripts you trust.

## Open three shells with one script

```sh
gladterm-daily lua examples/window.lua "$PWD"
```

In the new **Development** tab, one shell fills the left side and two share the
right. All three start in your current directory. Press **Ctrl+Shift+Space**
to move between them. Your original tab stays open.

Open [window.lua](../examples/window.lua) to see how this works. The first
argument becomes `arg[1]`, the directory passed to each shell. To make your
own two-pane layout, save a copy as `my-layout.lua`, change `"Development"`
to your project name and delete the line containing `direction = "down"`.
Run `gladterm-daily lua my-layout.lua "$PWD"` to try it. Each run creates a
new tab. See [window scripting](cli.md#trusted-lua-scripts) for more actions.

### Run a script automatically

Daily normally looks in `~/.config/gladterm-daily/`. If you set an absolute
`XDG_CONFIG_HOME`, use its `gladterm-daily` subdirectory instead. Choose the
hook by what you want to change.

- Put `gladterm.set_tab_title("Work")` in `window.lua` to name the first tab
  of a new local window. Try `gladterm-daily open`. Restoring a saved layout
  skips this [window hook](cli.md#on-startup).
- Put `env.MY_PROJECT = "demo"` in `startup.lua` to change the environment
  of every new session. Open a new shell tab and run `echo "$MY_PROJECT"`.
  Reattaching to a running shell skips this [session hook](startup.md).

Edit any existing file in place to keep your other settings. Remove the
example lines to undo the changes for future windows or sessions.

## Keep your own commands in a side panel

A docked view stays visible as you switch tabs. Start with the
[snippets view](../plugins/views/snippets.lua). It copies a command without
running it.

```sh
case "$XDG_CONFIG_HOME" in
  /*) views="$XDG_CONFIG_HOME/gladterm-daily/views" ;;
  *)  views="$HOME/.config/gladterm-daily/views" ;;
esac
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

If asked to replace an existing file, answer **n** to keep your changes.
Press **Ctrl+Shift+P**, search for **snippets** and press **Enter**.
Click **Show Rust checks**, then **Copy** on the first row. Paste into a
text editor to see `cargo check --workspace`.

Drag the **snippets** header onto the right edge of a terminal to split it.
Click **Copy** again. The same Rust list is still open. To keep it visible
across tabs again, select **snippets**, right-click the top-level tab and
choose **Move view to right dock**. [More pane controls](guide/workspace.md#launch-a-tab-or-split)

To customize it, run `echo "$views/snippets.lua"` to get the file path.
Open that file in your editor and replace
`"git status --short --branch"` with `"pwd"`. Save and click **Reload** in
the panel. The Git list opens again with `pwd` first. To remove the view,
close it and delete that copy. [More view examples](worker.md#add-a-custom-docked-view)

## Launch a Chat adapter

Inspect [the example](../plugins/length.chat.lua) before installing it.

```sh
gladterm-daily plugin install plugins/length.chat.lua
gladterm-daily run length
```

Send a message and check the returned length. Remove the installed copy with `gladterm-daily plugin remove length.chat.lua`. See [Chat adapters](chat-adapters.md) for the interface.
