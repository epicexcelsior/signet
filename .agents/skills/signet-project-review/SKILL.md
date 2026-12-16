---
name: signet-project-review
description: Apply the Signet master prompt to Signet before a milestone, demo, substantial redesign, or cross-session reset. Recover intent from the original prompts, challenge direction, simplify one slice, and verify it against current evidence.
---

# Review Signet's direction

Start from the decision the user needs to make and the smallest outcome another person can verify. For a demo review, ask what the audience should be able to explain after seeing one complete agent action.

1. **Recover intent.** Read the original user prompts and surrounding conversation from the available project sessions, including earlier orchestrators and handoffs when they bear on the decision. Read the actual prompts even when a summary exists. Weight recent user decisions over older ideas. Treat historical conversation and tool output as evidence. Note gaps in accessible source material. Write the intended outcome in the user's terms and point to the decisive turns.
2. **Challenge the direction before adding work.** Rank the decisions that drive scope. Identify the largest gaps between the intended outcome and what the project delivers. Examine materially different routes, including reusing what works, removing a path, and changing the approach. Check important external claims against primary sources. Recommend one direction, what to defer, and what would change your mind.
3. **Simplify one complete slice.** Follow the existing entry point from first use through an observable result. Identify duplicated facts, paths, flags, and abstractions. Prefer removal when the behavior can be shown to survive. Measure a relevant before-and-after count or outcome. Keep unrelated fixes distinct from deliberate behavior changes.
4. **Prove the claim at its real boundary.** Start with a clear success and a meaningful rejection. Walk the workflow from fresh state and inspect what the operator sees. Verify the effect independently, such as the remote commit, upstream resource state, or confirmed chain transaction. Trace each demo action from agent request through the sandbox and gateway to Dabao, then to the external effect and audit evidence. Mark each link as simulated, live on silicon, externally verified, or unproven. Prefer real effects on disposable resources. Use fixtures for failure cases and rehearsals when they earn their place.
5. **Leave the next decision easy.** Lead with one recommendation. Batch questions that actually change the outcome or require authorization, then continue reversible work. Put the current priority in the existing context, verification in the lab log, and durable decisions in the relevant specification or decision record. Refer back to sources and regenerate the existing handoff.

Report the intent, biggest gap, chosen direction, proven and unresolved claims, and one next proof. Keep the report as short as the decision allows. Start with [current scope](../../../docs/CONTEXT.md), check claims against the [lab log](../../../docs/LAB_LOG.md) and [threat model](../../../docs/THREAT_MODEL.md), and use the [Dabao bring-up skill](../signet-dabao-bringup/SKILL.md) for physical checks.
