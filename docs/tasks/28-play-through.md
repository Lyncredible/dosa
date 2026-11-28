# 28 · Windows and Linux play-through acceptance

| Platform | Owner | Coordination | Status |
| --- | --- | --- | --- |
| Windows | Windows worker | [Issue #163](https://github.com/Lyncredible/dosa/issues/163) | Verified opening-stage combat, score progression, and mid-stage restore in the Direct3D 12 event loop. Reached a later stage through the level selector and returned to DOS from the main menu in a separate run. Full campaign, post-ending exit, and native desktop input pending. |
| Linux | Linux worker | [Issue #162](https://github.com/Lyncredible/dosa/issues/162) | Verified opening-stage gameplay, final-stage launch through the level selector, and mid-stage restore through scripted input on Ubuntu. Generated GPU smoke passed on native Wayland with Vulkan. The supplied archive passed a separate WSLg GPU smoke. Full campaign, post-ending exit, and native desktop input pending. |

- Build the revision under test and run the [verification baseline](../../.agents/skills/verify-dosa/SKILL.md). Use the caller-supplied archive option in the desktop smoke harness to exercise archive mounting, graphics, and input.
- Launch Dosa through its normal desktop entry point. Mount the archive through the platform picker and play from its initial screen through the ending with the host keyboard and mouse. Return to the DOS prompt after the ending and close Dosa normally.
- Record the revision, platform, GPU backend, highest verified stage, ending, return to DOS, and normal window shutdown. Keep detailed evidence local. Use generated fixtures when adding regression coverage for emulator failures.
- The Windows master reviews worker PRs and checks both platform results against the current main revision. Rerun affected verification if later changes touch the tested paths. The master closes accepted issues and signals both workers to stop through GitHub after both play-throughs pass.
