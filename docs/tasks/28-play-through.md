# 28 · Windows and Linux play-through acceptance

Acceptance covers the emulator features the supplied workload exercises. Finishing the campaign is not required.

| Platform | Owner | Coordination | Status |
| --- | --- | --- | --- |
| Windows | Windows worker | [Issue #163](https://github.com/Lyncredible/dosa/issues/163) | Verified intro, mouse-driven menus, in-game prompt, opening-stage combat and scoring, defeat cinematic and high-score screen, level selector to a later stage, mid-stage save and restore, and return to DOS from the game menu in the Direct3D 12 event loop. Native desktop launch, picker, host input, and window close pending. |
| Linux | Linux worker | [Issue #162](https://github.com/Lyncredible/dosa/issues/162) | Verified readme viewer, title, mouse-driven menus, side selection, in-game prompt, opening-stage gameplay, level selector to the final stage, special actions, and mid-stage save and restore through scripted input on Ubuntu. Generated GPU smoke passed on native Wayland with Vulkan. Return to DOS, native desktop launch, picker, host input, and window close pending. |

## Required checks

Run each check on the current main revision on both platforms.

- Run the [verification baseline](../../.agents/skills/verify-dosa/SKILL.md) and the desktop smoke with the caller-supplied archive.
- Launch Dosa through its normal desktop entry point and mount the archive through the platform picker.
- With the host keyboard and mouse, reach the intro, the menus, and live gameplay with movement, firing, and scoring. Mouse input must enter and leave the window seamlessly.
- Reach a later stage through the in-game level selector.
- Save and restore guest state during gameplay.
- Leave the game through its menu, return to the DOS prompt, and close the Dosa window normally.

Record the revision, platform, GPU backend, and the result of each check. Keep detailed evidence local. Use generated fixtures when adding regression coverage for emulator failures. The Windows master closes both issues and signals the workers to stop through GitHub after both platforms pass.
