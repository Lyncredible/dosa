# 28 · Windows and Linux play-through acceptance

| Platform | Owner | Coordination | Status |
| --- | --- | --- | --- |
| Windows | Windows worker | [Issue #163](https://github.com/Lyncredible/dosa/issues/163) | Reached campaign selection and the in-game manual prompt. Ending and native input pending. |
| Linux | Linux worker | [Issue #162](https://github.com/Lyncredible/dosa/issues/162) | Reached gameplay through scripted input. Ending and native input pending. |

- Build the revision under test and run the [verification baseline](../../.agents/skills/verify-dosa/SKILL.md). Use the caller-supplied archive option in the desktop smoke harness to exercise archive mounting, graphics, and input.
- Launch Dosa through its normal desktop entry point. Mount the archive through the platform picker and play from its initial screen through the ending with the host keyboard and mouse. Return to the DOS prompt after the ending and close Dosa normally.
- Record the revision, platform, GPU backend, highest verified stage, ending, return to DOS, and normal window shutdown. Keep detailed evidence local. Use generated fixtures when adding regression coverage for emulator failures.
- The Windows master reviews worker PRs and checks both platform results against the current main revision. Rerun affected verification if later changes touch the tested paths. The master closes accepted issues and signals both workers to stop through GitHub after both play-throughs pass.
