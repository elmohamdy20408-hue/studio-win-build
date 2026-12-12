# Design note — role modules driven by one plan file (2026-11-21)

Source: a post Mahmoud shared (2:44 PM, someone else's post, not an instruction). Idea: a manager AI plus four cheap sub-agents, each owning one job (music, cuts, color tone per scene, etc.), taking orders from the manager via an .md file, to save tokens.

Relevance to Studio's auto-montage pipeline: structure it as separate role modules — cuts, color tone per scene, music — driven by a single plan file (markdown) the manager writes and modules read. Cheap to iterate: re-run one module without re-running the whole pipeline; plan file is human-readable and diffable in git.

Constraints: free only, no paid APIs. This is a design reference only, not a scope change — no build work from this note unless Mahmoud says so. Noted by parent's relay 2026-11-21 14:44.
