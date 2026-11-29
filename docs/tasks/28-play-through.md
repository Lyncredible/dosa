# 28 · Windows and Linux play-through acceptance

Acceptance covers the emulator features the supplied workload exercises. Finishing the campaign is not required.

| Platform | Owner | Coordination | Status |
| --- | --- | --- | --- |
| Windows | Windows worker | [Issue #163](https://github.com/Lyncredible/dosa/issues/163) | Passed with Direct3D 12. On 56cb439, posted Win32 input in the normal window covered the native ZIP and folder pickers, keyboard through the intro, menus, gameplay movement and firing, the level selector, save and restore from the native menu, the game exit to DOS, and a normal close. On a2a6cf2, real host input on a visible desktop covered the guest cursor following the pointer, free pointer exit to the caption and desktop with no cursor clip, and real clicks on the side selection and campaign map. Scripted runs verified scoring. |
| Linux | Linux worker | [Issue #162](https://github.com/Lyncredible/dosa/issues/162) | Passed on `82488e1` (Ubuntu 26.04, GNOME Wayland, Vulkan). Baseline, generated desktop smoke, and caller-supplied archive desktop smoke passed. The release app ran in a native Wayland window, driven by host keyboard and mouse events from a virtual input device. The GNOME portal picker mounted the archive. The run covered the intro, mouse-driven menus, gameplay with movement, firing, and scoring, seamless pointer entry and exit, save and restore through State slots, and the level selector to the final stage. The game's exit item returned to `C:\>`, `DIR` listed the drive, and the title-bar close button exited the app. |

## Required checks

Run each check on the current main revision on both platforms.

- Run the [verification baseline](../../.agents/skills/verify-dosa/SKILL.md) and the desktop smoke with the caller-supplied archive.
- Launch Dosa through its normal desktop entry point and mount the archive through the platform picker.
- With the host keyboard and mouse, reach the intro, the menus, and live gameplay with movement, firing, and scoring. Mouse input must enter and leave the window seamlessly.
- Reach a later stage through the in-game level selector.
- Save and restore guest state during gameplay.
- Leave the game through its menu, return to the DOS prompt, and close the Dosa window normally.

Record the revision, platform, GPU backend, and the result of each check. Keep detailed evidence local. Use generated fixtures when adding regression coverage for emulator failures. The Windows master closes both issues and signals the workers to stop through GitHub after both platforms pass.
