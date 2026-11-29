# 28 · Windows and Linux play-through acceptance

Acceptance covers the emulator features the supplied workload exercises. Finishing the campaign is not required.

| Platform | Owner | Coordination | Status |
| --- | --- | --- | --- |
| Windows | Windows worker | [Issue #163](https://github.com/Lyncredible/dosa/issues/163) | Verified intro, mouse-driven menus, in-game prompt, opening-stage combat and scoring, defeat cinematic and high-score screen, level selector to a later stage, mid-stage save and restore, and return to DOS from the game menu in the Direct3D 12 event loop. Native desktop launch, picker, host input, and window close pending. |
| Linux | Linux worker | [Issue #162](https://github.com/Lyncredible/dosa/issues/162) | On Ubuntu 26.04 with GNOME Wayland and Vulkan: baseline, generated desktop smoke, and the caller-supplied archive desktop smoke passed. Scripted input verified the readme viewer, title, mouse-driven menus, side selection, in-game prompt, gameplay with movement, firing, and scoring, the level selector to the final stage, special actions, mid-stage save and restore, and leaving through the game menu to the DOS prompt. The native window opened under XWayland and closed normally. Picker, physical keyboard and mouse, and seamless pointer checks need a person at the desktop, because injected host input does not reach the window. |

## Required checks

Run each check on the current main revision on both platforms.

- Run the [verification baseline](../../.agents/skills/verify-dosa/SKILL.md) and the desktop smoke with the caller-supplied archive.
- Launch Dosa through its normal desktop entry point and mount the archive through the platform picker.
- With the host keyboard and mouse, reach the intro, the menus, and live gameplay with movement, firing, and scoring. Mouse input must enter and leave the window seamlessly.
- Reach a later stage through the in-game level selector.
- Save and restore guest state during gameplay.
- Leave the game through its menu, return to the DOS prompt, and close the Dosa window normally.

Record the revision, platform, GPU backend, and the result of each check. Keep detailed evidence local. Use generated fixtures when adding regression coverage for emulator failures. The Windows master closes both issues and signals the workers to stop through GitHub after both platforms pass.
