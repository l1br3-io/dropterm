<!--
Feature PRs: link the maintainer-confirmed issue under "Linked issue".
Bug fixes, docs, and small enhancements: no issue needed.
-->

## Summary

<!-- What changed and why, in a sentence or two. -->

## Linked issue

<!-- For features: the maintainer-confirmed issue this implements. Otherwise: N/A. -->

## Testing

<!-- The `just check` result plus how you exercised the change: the tests added, the commands run, and one concise reproduction instruction for anything runtime-visible. The runtime-test walk stays with the maintainers. -->

## Self-review checklist

<!-- The Definition of Done's standing bar, in short; the full list is .agents/references/definition-of-done.md. -->
- [ ] Covered by tests that fail without this change and pass with it; no regressions
- [ ] `just check` green (fmt-check, clippy, tests, the extension gate, docs links)
- [ ] One logical change; no unrelated refactors
- [ ] Shipped behavior documented where applicable: a `docs/` page or section linked from README, new config keys in `docs/docs/configuration.md`
- [ ] I understand every line of this change and can explain it in review

## AI disclosure

<!-- If AI assisted this work: name the tool and what it did. The AI policy's bar: a human who owns every line. If none: None. -->
