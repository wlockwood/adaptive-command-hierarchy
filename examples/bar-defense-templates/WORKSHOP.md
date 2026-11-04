# Build and test a defense

Use the workshop to place a completed defense, test fresh attacks against it, and save examples for later study. For an exposed outpost, start with **Outpost · cost of aggression**: it measures income denied and the force and losses required for observed attacks. Choose **Survival · first mission break** when you want to ask whether a particular protection or region-denial mission holds.

## Open the workshop

First open [the local workshop](http://127.0.0.1:8877). If it loads, continue below. **Guide** opens this guide in a separate tab; **Take a tour** points out controls without changing your layout or starting a test.

If the address does not load, run this command from the ACH repository root—the folder containing `Cargo.toml` and `tools`—and keep that terminal open:

```powershell
python -B tools/serve-defense-workshop.py
```

Then open the address again. No battle starts until you click **Test defense**. For missing inputs, an occupied port or restarting an older server, see the [setup and troubleshooting reference](WORKSHOP-REFERENCE.md).

## Make your first example

This is a short practice assessment, not a recommended defense.

1. Under **Battlefield & mission**, choose the Supreme Isthmus challenge labelled **Protect extractors**. Leave **Defending faction** at **Armada** and click **Focus target**. Gold rings mark the extractors you are protecting. Red markers preview the registered spawn/approach; they are not live units or the exact force your test will buy.
2. Click **Beamer** in the defense palette, then click clear terrain between that approach and the extractors. Place three separated Beamers. A placement preview explains rejected positions; leave space around the extractor rings and other buildings. Press **Escape**, then click a defense to inspect it or drag it to move it. For this prepared challenge, the checked practice positions are **World X / World Z** `1664 / 1920`, `1792 / 1920` and `1920 / 1920`; the inspector lets you set exact coordinates. Select an unwanted gun and press **Delete** to remove it; **Ctrl+Z** undoes a layout edit. Click **Check layout** and resolve any errors before continuing.
3. Read **Installed value** and **Build work** below the map. **M + E/60** means metal plus energy divided by 60; for example, 570 metal and 5,400 energy count as 660 resource value. Work is a separate construction-work amount, not seconds or watts. Both totals must fit their displayed caps. Protected extractors are supplied mission assets and do not consume these defense caps.
4. Before testing, enter a useful **Layout name**, such as `Isthmus three-Beamer practice`, and **Designer notes** explaining your intended coverage. These fields are part of the evaluated layout; changing them after a test makes that evidence stale too.
5. Set **Evaluation mode** to **Outpost · cost of aggression** and **Attack family** to **Raiders · fast pressure**. Click **Quick first test**. It applies a 50% ceiling: the attack's resource target is half your installed **M + E/60**. This tests only the first force level; 50% is not a success probability or half your allowed defense cap. It also sets **Duration per battle (seconds)** to 60 and selects the **Registered** approach only. It keeps the current layout and mode, and does not start the test.
6. Read the test plan: one level × one approach gives one paired trial, meaning up to two battles. Each trial runs your defense and a matching **bare control** with the placed defenses removed. Both start in fresh worlds with the same targets and attack. Now click **Test defense**. **Cancel evaluation** stops an active test and retains its recorded evidence.
7. Click a recorded wave, then **Play** or drag the replay slider to inspect it. **Back to layout** returns to editing. The replay shows all units as a sampled referee view; it is not the attacker's perception. Read the outpost results using the next section before judging the design.
8. Click **Save example** without editing the tested layout or its name/notes. **Saved immutable example** confirms the save. Editing it later produces **Edited · save a new copy**; another save creates a separate example.

The 60 seconds is simulated time per battle, not a promised waiting time. Internally the simulator uses 30 ticks per second. A short test can finish without an attack reaching its objective; missing or inconclusive evidence remains unknown. Increase the duration or broaden approaches deliberately after checking the first replay.

## Read your first result

A **qualified** observation has passed the required native validation and routing checks for the claim being shown. Stalled or unsafe routing and incomplete evidence cannot establish successful defense. Qualification applies to individual observations and goals; it does not certify the layout for every attack.

The wave badge answers the selected defender mission:

| Wave result | What it establishes |
| --- | --- |
| **Resisted** | Your defense held the mission against a qualified attack, and the same attack broke its qualified bare control. |
| **Broken** | A qualified attack broke the defender mission. In **Protect extractors**, losing any selected extractor is a break; in **Deny the region**, first attacker entry is a break. Killing it afterward does not undo that break. |
| **Unknown** | Routing, validation, missing evidence or the available duration prevents the claim. A control that holds to the horizon cannot establish that your defenses caused success. |

Read the reason printed in each wave card. In the outpost report, open **All sampled trials and production effects** and inspect **Time / evidence** for per-goal unknowns; **Evidence limits and assumptions** gives the general limits. A **Broken** protection wave means at least one extractor was lost, which need not achieve every production-denial or foothold objective.

For your first outpost result, leave **Observed attacker objective** at **Destroy 25% of initial production**. Production is the selected extractors' initial metal per second, weighted by richness, rather than their count: losing one rich extractor can deny more income than losing one poor extractor. A plotted point means the attacker achieved that objective. Among these successful attacks, further left means less force committed and lower means less attacker loss; cheap successes are a warning for your defense.

Both commitment and loss use **M + E/60**. **Lost by objective confirmation** means losses by the first replay snapshot that confirms the selected goal. Bounds show uncertainty between recorded samples. **Final episode losses** count later attrition too; do not charge those later losses to an earlier production raid automatically. Read the time bounds in the table alongside the chart.

The optional **Show attacker preference scenarios** panel applies declared analysis assumptions; these are not choices you had to make when setting up the battle. **Against your defense** means the attacker found an observed raid meeting that scenario's assumptions. A report with no such observed attack has found none in the tested evidence, with its unknowns and coverage; it does not prove deterrence.

The purple area has two uses. In **Deny the region**, entry itself breaks the mission. In a protection challenge using Outpost mode, **SAMPLED FOOTHOLD AREA** marks the separate clearing-and-hold study area: entry alone does not establish a foothold or break extractor protection.

The sampled clearing-and-hold objective is an optional later study. For worked examples, opponent assumptions and comparison rules, continue to the [outpost assessment guide](OUTPOST-ASSESSMENT.md).

## Visual tour

These five images show the real workshop with separate QA layouts and previously recorded demonstration results. They illustrate the controls and interpretation, not a best defense or the expected result of your first test. Each caption follows that image's numbered callouts.

### 1. Choose the challenge and orient yourself

![Workshop overview with numbered challenge, faction, palette, map, mode and guide controls](images/workshop-tour/01-overview.png)

**1** Choose **Battlefield & mission**. **2** Select **Defending faction**. **3** Choose a defense from the palette. **4** Use the tactical canvas and **Focus target** to locate the mission. **5** Choose **Evaluation mode**. **6** Open **Guide** separately to keep these instructions beside your layout.

### 2. Place and edit

![Defense placement with numbered palette, canvas, inspector, rotate and undo controls](images/workshop-tour/02-place-and-edit.png)

**1** Select a palette card. **2** Click valid terrain to place it. **3** Select a placed defense to inspect or edit **World X** and **World Z**. **4** Use **Rotate** or **R**. **5** Use **Undo** or **Ctrl+Z** if needed. Read installed value and work below the map, then click **Check layout** before testing.

### 3. Run a small test and inspect its replay

![Test settings and sampled replay with numbered preset, workload, test, waves, play and slider controls](images/workshop-tour/03-test-and-replay.png)

**1** Apply **Quick first test**; it changes settings without running. **2** Read the planned paired workload. **3** Click **Test defense** when ready. **4** Afterward select a recorded wave. **5** Click **Play**. **6** Drag the slider to inspect a sampled frame. This recorded example used two approaches and four battles; applying the preset would select only Registered and reduce the plan to two battles.

### 4. Read the cost of an observed attack

![Outpost assessment with numbered coverage, attacker objective, frontier chart and frontier table](images/workshop-tour/04-outpost-results.png)

**1** Check coverage and unknowns. **2** Select **Observed attacker objective**. **3** Read the chart as successful observed attacks for that objective. **4** Read **Committed**, **Lost by objective confirmation**, **Final episode losses** and **Objective time** in the table. The [worked interpretation](OUTPOST-ASSESSMENT.md) explains why a cheap successful raid is a warning for the defense. Open **Show attacker preference scenarios** to inspect the optional attacker priorities.

Here, the defended **Opposite** raid reaches 25% production destruction at 9–9.5 seconds with 0 sampled losses by confirmation, then 56.7 final losses. Its chart dot overlaps the bare **Registered** point at 283.3 commitment and 0 confirmation loss. Those frontier rows are independent selected observations, not a paired comparison. The **Registered · Resisted** wave badge describes a different defended attack.

### 5. Save and compare examples

![Save state, saved example library and matching-context comparison controls](images/workshop-tour/05-save-and-compare.png)

Set **Layout name** and **Designer notes** before testing so the saved assessment stays attached. After testing, **1** check the save status, **2** click **Save example**, and **3** use **Export JSON** for a portable copy. **4** Choose a saved assessment under **Compare a saved outpost assessment**. **5** Click **Compare matching context**. **6** Read matching coverage and investment. This screenshot compares the recorded example with itself to demonstrate the controls, so its effects are zero. Comparison leaves the current layout in place; **Saved examples** reloads a layout instead.

## Make one change and compare it

Save the first assessed layout before editing it. If you reload that assessed example from **Saved examples**, its saved evaluation settings, including seed and hold window, are restored. Change the defenses: move a gun, remove one to reduce cost, or try barriers. Set the new name and explain that change in the notes before retesting. Keep the challenge, targets, region, faction, attack family, seed, duration, approaches and hold window fixed. Click **Check layout**, **Test defense**, then **Save example** to create a new example.

Select the earlier assessment under **Compare a saved outpost assessment** and click **Compare matching context**. The report shows matching attacks and unmatched coverage; changing installed cost also changes the force sizes sampled by the percentage ladder. It therefore gives no overall winner across unequal coverage. See [how to interpret the comparison](OUTPOST-ASSESSMENT.md).

**Export JSON** downloads a portable example; **Import JSON** loads one for inspection. Save imported work to add it to this server's library. Editing a layout or changing evaluation settings makes previous evidence stale; an earlier replay retains its recorded scene and does not become a test of the new design.

## Controls to keep handy

| Action | Control |
| --- | --- |
| Place a defense | Click a palette card, then valid terrain |
| Select or move | **Escape** or **Select**, then click or drag a defense |
| Rotate / remove | **R** / **Delete**, or the inspector buttons |
| Undo a layout edit | **Ctrl+Z** or **Undo** |
| Pan / zoom | Drag empty terrain or middle-drag / mouse wheel or **+** and **−** |
| Survey / return to mission | **Fit** / **Focus target** |
| Exact position | Select a defense, then edit **World X** and **World Z** |
| Leave a tour | **Close** or **Escape**; **Next** and **Back** move through steps |

Map coordinates and nominal ranges use **elmos**, the game's world-distance unit. An inspector footprint square spans 16 elmos, so a 2 × 2 footprint spans 32 × 32 elmos.

## What a test covers

The ladder begins at **50% of installed defense resource value**, increasing by **10 percentage points** to the chosen ceiling. It uses actual spending, not the allowed cap. Whole attacker packets must fit each target; the actual force can cost less than the target. An unaffordable wave runs no battle and is not a victory. Every level and approach has fresh defended and bare worlds; damage never carries between them.

Outpost mode continues after mission breaks. Survival mode can stop at the first qualified break using **Stop at first qualified mission break** in **Evaluation settings**. With four approaches, a 70% outpost ceiling allows up to 24 battles; the default 300% ceiling allows up to 208. The first-test preset limits this to two. Only one evaluation job runs at a time.

All placed guns, walls, teeth and stationed artillery consume resource and work budget. Shellshocker and Wolverine are stationary conversions retaining their source costs, health and weapons; attacking artillery retains its mobile definitions. **Artillery · defense counter** needs its own interpretation and appropriate support.

The workshop studies completed layouts. It does not model construction order, repairs, mobile QRF or bomber support, and saving examples does not automatically train or promote a policy. Terrain masks and range rings are approximations; a ring alone does not prove a clear shot or full BAR engine parity.

[Outpost assessment](OUTPOST-ASSESSMENT.md) · [Setup, files and troubleshooting](WORKSHOP-REFERENCE.md)
