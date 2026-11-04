# Assess the cost of attacking an outpost

Use **Outpost · cost of aggression** to ask what an observed attack achieved, how much force it committed and how much it lost. Start with the [first workshop example](WORKSHOP.md) if you have not placed and tested a layout yet.

An exposed outpost can lose an extractor yet still delay denial, preserve income or impose losses. This report keeps those effects visible. It does not estimate whether an opponent would attack or what they believe the site is worth.

## Run a useful assessment

1. Choose a **Battlefield & mission**, **Defending faction** and **Attack family**, place defenses and click **Check layout**. Set **Layout name** and **Designer notes** before testing; editing either afterward makes the evidence stale.
2. Select **Outpost · cost of aggression** under **Evaluation mode**. For a bounded first look, click **Quick first test**, inspect its settings and test plan, then click **Test defense** separately.
3. To extend that study, select **Public-terrain approaches**: **Registered**, **Opposite**, **Left flank** and **Right flank**. Unsafe staging or unqualified routing remains unknown.
4. Choose **CEILING** and **Duration per battle (seconds)**. The ladder runs 50%, 60%, 70%… of installed **M + E/60** through the ceiling, continuing after mission breaks. Each level/approach has a fresh defended battle and its own bare control with defenses removed.
5. Inspect the **SAMPLED FOOTHOLD AREA**. With no defense selected, the inspector exposes **Region min X**, **Region min Z**, **Region max X** and **Region max Z**. Set **Sampled foothold hold window (seconds)**; the default is 10. This is a measurement assumption, not a QRF arrival deadline.
6. Inspect waves and replays, read coverage and unknowns, then **Save example** to retain the assessment bound to its exact layout and settings.

The first-test preset allows up to two battles: 50% ceiling, Registered only, 60 simulated seconds per battle. A 70% ceiling over four approaches allows up to 24 battles; 300% over four allows up to 208. Unaffordable or unsafe rows can consume fewer. **Cancel evaluation** retains recorded evidence; spent native calls are not silently retried.

## Separate the defender mission from the attacker objective

**Resisted** and **Broken** describe the defender mission selected by the challenge. **Protect extractors** fails when any selected extractor is lost; **Deny the region** fails on first attacker entry. A qualified break stays observed even if the bare control is unqualified. Resistance requires a qualified defense that holds and a qualified bare control that breaks. A broken mission need not mean the attacker achieved every outpost goal: losing one poor extractor might break protection while destroying less than 25% of initial production.

The outpost report's **Observed attacker objective** selects an attacker goal instead:

| Attacker objective | Evidence required |
| --- | --- |
| Destroy 25% / 50% of initial production | Destruction of that fraction of the selected extractors' initial income, weighted by richness |
| Destroy all selected extractors | All selected extractors destroyed |
| Sampled clearing-and-hold proxy | All selected extractors and armed placed defenses cleared, with a living attacker observed inside the study region throughout the selected sampled window |

Entry into the sampled foothold area alone does not establish the proxy. A sampled foothold does not prove continuous occupancy between samples, rebuilding, survival against counterattack or actual ownership transfer. In a **Deny the region** challenge, the same region also has the separate first-entry mission rule.

**Qualified** means the native result and required evidence passed the applicable checks. Each goal can still be unknown when its required frames or time bounds are missing. A qualified goal that is **not observed** by the horizon is different from an unknown goal. Neither is evidence of what happens after the test ends.

## Read the chart and table together

**Committed** is the whole attack force's resource value: **M + E/60**, metal plus energy divided by 60. Surviving units remain committed assets, rather than being counted as spent. Build work is a separate amount; it is not elapsed time.

**Lost by objective confirmation** is sampled cumulative attacker loss by the first replay snapshot confirming the selected objective. The report keeps lower and upper bounds between recorded samples and uses the upper bound for its frontier and preference choices. **Objective time** is also shown with sampled bounds. **Final episode losses** are the native losses at the end of the episode and can be much higher. All commitment and loss values use **M + E/60**.

In the recorded demonstration shown in the visual tour, a 50% **Opposite** attack committed **283.3** value and destroyed at least 25% of initial production at **9–9.5 seconds**, with **0** sampled attacker losses by confirmation. Its final losses were **56.7**. For the **Cheap harassment** assumptions, that is an observed cheap successful raid against this layout; later attrition does not erase the earlier denial. These numbers describe that saved demonstration, not universal balance or the expected result of your first test.

In the fourth tour image, that defended Opposite point overlaps the bare Registered point because both have 283.3 commitment and 0 losses by confirmation. The table distinguishes their approach and timing. Frontier rows are independently selected observations, not necessarily a defended/bare pair from the same approach. The Registered wave's **Resisted** badge concerns the defended Registered attack, not the Opposite raid plotted here.

The controller does not simulate objective-triggered withdrawal or escape, so this remains an observed committed attack, not an optimized raid.

The **frontier** retains successful qualified observations for which no other observed attack is as good or better in commitment, losses by goal confirmation and time, with at least one improvement. The chart shows commitment versus goal-confirmation losses; further left and lower means a cheaper successful attack on those two measures, not a stronger defense. The table preserves time and loss bounds. A point represents an attacker success for the selected goal. It is a sampled alternative, not an exact breaking threshold or a probability.

Click a current defended point or **Play this raid** to inspect its replay. Read the reason on an unknown wave card. Open **All sampled trials and production effects** for the full tested set and its **Time / evidence** column for per-goal reasons. Read **Evidence limits and assumptions** for the report's general qualifications.

## Read production effects

The report records income generated and denied over the observed horizon, income preserved relative to a qualified matching bare control, and the richness-weighted fraction of production destroyed. Losing one poor extractor differs from losing one rich extractor. Sampled times to 25%, 50% and 100% destruction keep their timing bounds.

The paired difference can attribute additional preserved income to your placed defenses only when both episodes provide qualified production evidence at matching observed horizons. A naturally inaccessible site or failed control does not earn automatic defensive credit.

Sampled mobilized resource-seconds measure living force value multiplied by its time exposed in the episode. They do not assign an economic price to that time or turn surviving commitment into expenditure.

## Read attacker-preference scenarios from the attacker's side

Open **Show attacker preference scenarios** below the frontier table. Its cards apply declared analysis assumptions to successful observed attacks; they are not battle settings you had to choose before testing:

| Scenario | Attacker goal | Priority, in order | Maximum loss by goal confirmation |
| --- | --- | --- | --- |
| Cheap harassment | Destroy 25% of initial production | Least losses, then smallest commitment, then shortest time | 25% of committed value |
| Determined denial | Destroy all selected extractors | Smallest commitment, then losses, then time | 100% |
| Resource acquisition (sampled foothold proxy) | Sampled clearing-and-hold proxy | Smallest commitment, then losses, then time | 100% |

**Against your defense: attacker has an observed raid meeting these assumptions** means an attacker achieved that scenario's goal within its declared loss tolerance. It is an attacker option against the layout, not praise for the defense. **Without defenses** applies the same assumptions to the bare control.

If a card reports no observed raid meeting its assumptions, check total trials, successes, acceptable attacks and unknown counts beside it. That result does not mean a real opponent was deterred, nor that an untested force or approach would fail.

## Compare one saved layout with another

1. Save your first assessed design with a meaningful name and notes. If starting from the library, click its **Saved examples** entry to restore the layout and its saved outpost settings, including seed and hold window.
2. Change the defenses and set the new name/notes before testing, keeping study settings fixed. Then **Check layout**, **Test defense** and **Save example** again to create a new copy.
3. Under **Compare a saved outpost assessment**, choose the first design and click **Compare matching context**. This compares saved evidence; it does not replace your current layout.
4. Read the overlaid frontiers, **Matching attack signatures**, current-only/saved-only counts, defense investment and **Matched attack effects** together.

Comparison requires matching map, catalog and evaluator identity; challenge and mission; selected targets and region; threat family; seed; duration; approach set; hold window; and analysis method. Different layouts and spending are intended. Keep faction fixed when making your first comparison so you change one thing at a time.

Percentage levels are based on each design's installed value. A cheaper design therefore samples different force sizes at the same percentages. Matched effects require identical actual attacker signatures, including spawn positions; unmatched coverage stays separate. Effects are **current minus saved**. More generated income favors the current layout; more attacker losses also means more attrition, while a positive attacker objective-time difference means the goal took longer.

There is no aggregate winner across unequal evidence. A cheaper layout can remain worth studying even when it loses an extractor; inspect added raid burden, income preserved and capital committed. Old survival examples remain usable layouts. Historical reports with another loss method need reanalysis or a fresh assessment before comparison, and no example automatically becomes a learned policy.

[Workshop usage and visual tour](WORKSHOP.md) · [Setup, files and troubleshooting](WORKSHOP-REFERENCE.md)
