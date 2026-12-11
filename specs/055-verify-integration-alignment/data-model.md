# Data model — Compatibility verification

| Entity | Fields | Relationship and validation |
| --- | --- | --- |
| Compatibility entry | Surface, read path, supported installation scope, capture status, fallback | An automatic claim references a native observation pair for its exact scope and environment. An instruction-only entry points to manual guidance. |
| Native automatic observation | Surface, client and RGT versions, OS, architecture, installation scope, read path, registration loaded, outcome, result preservation, neutral response acceptance, captured values and lineage | Pair a success with a no-value outcome on the same environment and path. Success includes exact snapshot match, node IDs, source lines, and capture attribution. A no-value outcome adds zero roots. |
| Manual workflow observation | Surface, host version, platform, scope, guidance-loading outcome, input method, expected values, observed provenance | Supports guidance usability for the observed workflow. Manual recording evidence stays separate from automatic pairs. |
| Verification limitation | Selected workflow, attempted environment, specific blocker or unsupported result form, effect on claim, fallback | Recorded in verification notes. The affected path stays unverified unless independently supported for the exact claimed environment. |

Native outcomes can support a scope-specific claim once both qualifying observations exist. A partial or failed attempt can support the no-value side only when its native behavior meets the evidence contract. Publish synthetic fixture results and vendor findings as separate evidence types.
