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
Press **Ctrl+Shift+X**, search for **snippets** and press **Enter**.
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

## Try a Reader plugin on terminal output

The [inline plugin](../plugins/inline.lua) adds buttons beside issue numbers.
Try it directly from the source file without installing it.

```sh
gladterm-daily open --plugin "$PWD/plugins/inline.lua" -- bash --noprofile --norc -i
```

In the **new window**, run `printf 'See #42 for details.\n'`. Press **F6**
to open Reader. Click **Copy** beside `#42` to copy just the issue number.
Click **Ask**, keep **Next steps** and choose **Add to draft**. The draft
reads `What is next for #42?`. Nothing is sent. Press **F6** to return to
Bash. The original shell is waiting for this window to close.

To [reuse the plugin](worker.md#manage-plugins-for-the-current-tab), run
`gladterm-daily plugin install plugins/inline.lua`. Press **Ctrl+Shift+P**
in the tab you want to change, select **inline.lua** and click **Apply**.
Choose **Disable** in the same panel to turn it off for that tab.

## Show command results with a launch adapter

An adapter starts a program and reads events from it. Read
[status.adapter.lua](../plugins/status.adapter.lua) before running it.
Adapters can launch commands with your permissions. This one starts a fresh
Bash and records prompt numbers and exit codes.

```sh
gladterm-daily plugin install plugins/status.adapter.lua && gladterm-daily run status
```

If installation reports an existing file, use `gladterm-daily plugin list`
to find the installed copy. Read it before running `gladterm-daily run status`.

At the **new** `status$` prompt, type `true` and press **Enter**, then type
`false` and press **Enter**. They print nothing. Press **F6** to see two
cards, most recent first. Exit status 1 belongs to `false` and 0 to `true`.
Press **Ctrl+Shift+E**, then **Alt+1**. The draft now contains `pwd`.
Press **F6** to see that Bash is still waiting at an empty prompt.

To change the draft templates, find the installed copy with
`gladterm-daily plugin list`. Edit `input.templates` and press **F5** in
Reader. Changes to `launch` take effect the next time you run the adapter.
See [launch adapters](worker.md#write-a-launch-adapter) for details.

## Clean up

Closing a window can leave shells running. To remove a test tab and its
sessions, right-click **that test tab**, choose **Close tab and session** and
review the confirmation. This ends its programs and deletes their history.
To uninstall a plugin you added, run `gladterm-daily plugin remove inline.lua`
or `gladterm-daily plugin remove status.adapter.lua`.
