# Try GladTerm on a Windows PC in 15 minutes

Automated tests on Windows use one screen and never sign out. This page is for a person with a real PC. Use test files only, and note the version of Windows, the scaling of each screen and every step that differs.

## Sign out with unsaved work

Save your work in other programs first.

| Do this | You should see |
| --- | --- |
| Run `ping -t localhost` in a terminal. Open a text file in Editor, type a word and do not save. Sign out from the Start menu. | Windows stops and shows GladTerm. Note whether the text **Unsaved changes** appears with it. |
| Choose **Cancel**. | GladTerm asks about the file. The word is still there, and `ping` is still running. |
| Choose **Save** in the question. | The file is saved, and the window stays open. |
| Type another word, sign out, choose **Cancel** and discard the change in the question. Within two minutes, sign out again and choose **Cancel** if you can. | The window stays after the first time. The second time Windows does not stop for this file. |
| Repeat the first two steps with a draft in Chat and with an edited field in Settings. | The window with the draft or Settings comes to the front. Nothing is lost. |
| Type a draft in Chat, close its tab with **Keep draft & detach**, sign out and choose **Cancel**. | GladTerm asks whether to keep the window open or to close it and discard the draft. |
| Open a second window without unsaved work and repeat the first two steps. | Both windows are still open. |
| Open the same file in two windows, type a word, sign out and choose **Cancel**. | One of the windows shows the file. Both are still open. |
| Copy a large file in Files, sign out during the copy and choose **Cancel**. | Windows shows GladTerm, if possible with **Updating files…**. The copy goes on, and the window stays. |
| Repeat the copy and choose **Sign out anyway**. Sign in. | No incomplete copy has the final name. |
| Start an agent, let it answer once, type a word in Editor and choose **Sign out anyway**. Sign in and start GladTerm. | The word is lost. The tabs and splits are back. The agent continues its conversation if that setting is on. |
| Save everything, change a split and sign out. | No question and no noticeable wait. The new split is back after you sign in. |

## Two screens

Set one screen to 100% and the other to 150%. Do the first two steps in both directions.

| Do this | You should see |
| --- | --- |
| Move GladTerm to the second screen. Open Settings, Search and a new window. | All of them open there, at their usual size. |
| Close GladTerm on the second screen and start it again. Repeat with a maximized window. | It returns to that screen with the same size. |
| Close it there, unplug the screen and start it again. | The whole window is visible on the other screen. |
| Plug the screen in again, in another port if possible, so that Windows can give it another number. Start GladTerm again. | The whole window is visible at its usual size. Note on which screen it opens. |

The same steps are useful on a Mac with two screens.

## Files and pictures

| Do this | Note |
| --- | --- |
| Copy a file in Explorer and paste it into a terminal. | GladTerm does not support this yet, so nothing happens. Note whether you expected the path. |
| Copy a picture in GladTerm, for example a screenshot of a pane. Paste it into Paint, Word and a browser. | Which of them accept it. GladTerm offers only the format PNG. |
| Move a test file to the Recycle Bin that is larger than the limit in the properties of the Recycle Bin. | Whether Windows or GladTerm asks before the file is deleted for good. |
