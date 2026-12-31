# Try GladTerm on a Windows PC in 15 minutes

Automated tests on Windows use one screen and never sign out. This page is for a person with a real PC. Use test files only, and note the version of Windows, the scaling of each screen and every step that differs.

## Sign out with unsaved work

Save your work in other programs first.

| Do this | You should see |
| --- | --- |
| Open a text file in Editor, type a word and do not save. Sign out from the Start menu. | Windows stops and shows GladTerm with **Unsaved changes**. |
| Choose **Cancel**. | GladTerm is open and asks about the file. The word is still there. |
| Cancel the question. Undo the change in the file. Repeat this with a draft in Chat and with an edited field in Settings. | The same. For Settings, its window comes to the front. |
| Open a second window without unsaved work and repeat the first step. Then choose **Cancel**. | Both windows are still open. |
| Repeat the first step and choose **Sign out anyway**. Sign in and start GladTerm. | The word is lost. The tabs and splits are back, with new shells. |
| Save everything, change a split and sign out. | No question and no noticeable wait. The new split is back after you sign in. |
| Copy a large file in Files and restart Windows during the copy. | Windows may wait a few seconds. No half copy has the final name. |

## Two screens

Set different scaling for the screens, such as 100% and 150%.

| Do this | You should see |
| --- | --- |
| Move GladTerm to the second screen. Open Settings, Search and a new window. | All of them open there, at their usual size. |
| Close GladTerm on the second screen and start it again. Repeat with a maximized window. | It returns to that screen with the same size. |
| Close it there, unplug the screen and start it again. | The whole window is visible on the other screen. |

The same steps are useful on a Mac with two screens.

## Files and pictures

| Do this | Note |
| --- | --- |
| Copy a file in Explorer and paste it into a terminal. | GladTerm does not support this yet, so nothing happens. Note whether you expected the path. |
| Copy a picture in GladTerm, for example a screenshot of a pane. Paste it into Paint, Word and a browser. | Which of them accept it. GladTerm offers only the format PNG. |
| Move a test file to the Recycle Bin that is larger than the limit in the properties of the Recycle Bin. | Whether Windows or GladTerm asks before the file is deleted for good. |
