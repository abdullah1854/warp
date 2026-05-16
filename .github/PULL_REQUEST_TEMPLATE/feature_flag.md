This PR template helps ensure that as we launch new features we appropriately communicate, track, document, make them accessible, etc.

## PRD checklist

- [ ] Plan for how to measure success quantified by metrics

## Coding checklist

- [ ] Test in dev for a week
- [ ] Telemetry in code
- [ ] A11y (if applicable, document keyboard navigation, screen-reader impact, and focus behavior)
- [ ] Add to Command Palette (if applicable)
- [ ] Add toggle setting(s) to command palette (if applicable)
- [ ] Add to Mac Menu (if applicable)
- [ ] Add keybinding (if applicable) and verify it does not conflict with existing shortcuts
- [ ] Sanity check within the app that it does not clash other keybindings
- [ ] No sensitive info in logs
- [ ] No crashes on dev related to the feature
- [ ] No performance regression on dev. Include local measurements or trusted-dashboard validation when available.
- [ ] Feature works fine, and no regression, over SSH when applicable. If SSH infrastructure is unavailable from a fork, document the coverage gap and expected trusted-CI validation.
- [ ] Have we explicitly brainstormed how this feature will be discovered by developers?
- [ ] Link to Figma mocks
- [ ] Tested on multiple themes (both dark and light)
- [ ] If the feature being released relies on some server API, has that server API been stable on production for at least one full server release cycle? See the [Server API Guide](../../docs/server-api.md) for more details.

## Content checklist

- [ ] Help content
- [ ] Changelog entry (add entry below)
- [ ] [Telemetry entry](https://docs.warp.dev/getting-started/privacy#exhaustive-telemetry-table) (if applicable)
- [ ] Metrics dashboard in Metabase
- [ ] Tweet (if appropriate)
- [ ] Blog post (if appropriate)

## Changelog

CHANGELOG-NEW-FEATURE: {{Insert a changelog entry here}}
