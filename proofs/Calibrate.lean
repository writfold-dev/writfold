import Lean
import Aeneas
import Calculus
import Writfold
import TautenMachine.Calibrate

/-!
# In-Lean proof calibration (tauten 2.0, #1898)

Single-session kernel-replayed calibration of all claimed extracted functions
and their theorems, built on `TautenMachine.Calibrate`.

Local multi-library (`Writfold` + `Calculus`) and `Option.none` / `List.nil`
extensions bridge `tauten-dev/tauten#227` until upstream lands them in
`TautenMachine.Calibrate`.
-/

open Lean Elab Command Meta Tauten.Calibrate

namespace Writfold.Calibrate

private partial def mapReturnBodyFixed (type : Expr) (mkRet : Expr → List (String × Expr)) :
    List (String × Expr) :=
  match type with
  | .forallE n vt tb bi =>
    (mapReturnBodyFixed tb mkRet).map fun (lbl, vb') => (lbl, .lam n vt vb' bi)
  | t => mkRet t

private def directDepsFull (inScope : Name → Bool) (info : ConstantInfo) : Array Name := Id.run do
  let mut out : Array Name := #[]
  let mut seen : NameSet := {}
  for c in info.type.getUsedConstants do
    if inScope c && !seen.contains c then
      seen := seen.insert c
      out := out.push c
  if let some v := info.value? (allowOpaque := true) then
    for c in v.getUsedConstants do
      if inScope c && !seen.contains c then
        seen := seen.insert c
        out := out.push c
  return out

private def buildIndexMulti (env : Environment) (extractedLib : Name) (proofLibs : List Name) : Index := Id.run do
  let inScope := fun c => inLib env extractedLib c || proofLibs.any (inLib env · c)
  let mut deps : NameMap (Array Name) := {}
  let mut revDeps : NameMap (Array Name) := {}
  let mut enumAlts : NameMap Name := {}
  let mut nullaryCtors : NameMap (Array Name) := {}
  let modNames := env.header.moduleNames
  let modData := env.header.moduleData
  for i in [:modNames.size] do
    let modName := modNames[i]!
    if !(extractedLib.isPrefixOf modName || proofLibs.any (·.isPrefixOf modName)) then
      continue
    for decl in modData[i]!.constNames do
      let some info := env.find? decl | continue
      let ds := directDepsFull inScope info
      deps := deps.insert decl ds
      for d in ds do
        revDeps := revDeps.insert d ((revDeps.getD d #[]).push decl)
      match info with
      | .inductInfo iv =>
        if iv.name != ``Bool then
          let mut nullary : Array Name := #[]
          for ctor in iv.ctors do
            if let some (.ctorInfo ci) := env.find? ctor then
              if ci.numParams == 0 && ci.numFields == 0 then
                nullary := nullary.push ctor
          if nullary.size >= 2 then
            nullaryCtors := nullaryCtors.insert iv.name nullary
            for j in [:nullary.size] do
              enumAlts := enumAlts.insert nullary[j]! nullary[(j + 1) % nullary.size]!
      | _ => pure ()
  return Index.mk deps revDeps enumAlts nullaryCtors

private def isBoilerplateEx (env : Environment) (c : Name) : Bool :=
  isBoilerplate c || env.isProjectionFn c

private def claimExtractedClusterFixed (env : Environment) (extractedLib : Name) (idx : Index)
    (spec : ClaimSpec) : Array Name := Id.run do
  let mut out : Array Name := ownedCluster env extractedLib idx spec.fn
  let mut seen : NameSet := {}
  for c in out do seen := seen.insert c
  for thm in spec.theorems do
    let some info := env.find? thm | continue
    for c in info.type.getUsedConstants do
      if out.size >= 16 then break
      if !seen.contains c && inLib env extractedLib c && !isBoilerplateEx env c then
        if let some (.defnInfo _) := env.find? c then
          for h in ownedCluster env extractedLib idx c do
            if out.size < 16 && !seen.contains h then
              seen := seen.insert h
              out := out.push h
  return out

private def modelClusterMulti (env : Environment) (proofLibs : List Name) (idx : Index) (thm : Name) : Array Name := Id.run do
  let mut out : Array Name := #[]
  let mut seen : NameSet := {}
  let mut frontier : Array (Name × Nat) := #[(thm, 0)]
  while frontier.size > 0 do
    if out.size >= 64 then break
    let (u, depth) := frontier[0]!
    frontier := frontier.eraseIdxIfInBounds 0
    if depth >= 3 then continue
    for d in idx.deps.getD u #[] do
      if seen.contains d || isBoilerplateEx env d then continue
      seen := seen.insert d
      if proofLibs.any (inLib env · d) then
        match env.find? d with
        | some (.defnInfo _) =>
          out := out.push d
          frontier := frontier.push (d, depth + 1)
        | some (.thmInfo _) =>
          frontier := frontier.push (d, depth + 1)
        | _ => pure ()
  return out

private def unfoldAbbrev (env : Environment) (ty : Expr) : Expr :=
  match ty with
  | .const n [] =>
    match env.find? n with
    | some (.defnInfo d) =>
      if d.hints == .abbrev then d.value else ty
    | _ => ty
  | _ => ty

private def returnConstPerturbationsMulti (env : Environment) (idx : Index) (retTy : Expr) : List (String × Expr) :=
  let retTy := unfoldAbbrev env retTy
  let base := returnConstPerturbations idx retTy
  if retTy.isConstOf ``Nat then
    base ++ [("const-2", .lit (.natVal 2))]
  else
    base

private def generatePerturbationsMulti (env : Environment) (idx : Index) (cluster : Array Name) :
    Array (String × Name × Expr) := Id.run do
  let mut out : Array (String × Name × Expr) := #[]
  for target in cluster do
    let some (.defnInfo d) := env.find? target | continue
    for (lbl, pVal) in mapReturnBodyFixed d.type (returnConstPerturbationsMulti env idx) do
      if pVal != d.value then
        out := out.push (s!"{lbl}@{target.getString!}", target, pVal)
  for target in cluster do
    let some (.defnInfo d) := env.find? target | continue
    for k in [:4] do
      match replaceNth swapIte? k d.value with
      | some v' => if v' != d.value then out := out.push (s!"ite-swap#{k}@{target.getString!}", target, v')
      | none => break
  for target in cluster do
    let some (.defnInfo d) := env.find? target | continue
    for k in [:4] do
      match replaceNth flipBool? k d.value with
      | some v' => if v' != d.value then out := out.push (s!"bool-flip#{k}@{target.getString!}", target, v')
      | none => break
  for target in cluster do
    let some (.defnInfo d) := env.find? target | continue
    for k in [:4] do
      match replaceNth (swapCtor? idx.enumAlts) k d.value with
      | some v' => if v' != d.value then out := out.push (s!"ctor-swap#{k}@{target.getString!}", target, v')
      | none => break
  return out

def runWritfoldCalibration (extractedLib : Name) (proofLibs : List Name) (chunks : List (List ClaimSpec)) : CommandElabM Unit := do
  let (effShardIdx, effShardCount) ←
    match ← liftIO parseShardEnv with
    | some (k, n) => pure (k, n)
    | none => pure (0, 1)
  let totalAll := chunks.foldl (fun acc c => acc + c.length) 0
  let env ← getEnv
  let idx := buildIndexMulti env extractedLib proofLibs
  let mut tag : Nat := 0
  let mut totalPerturbations : Nat := 0
  let mut selectedCount : Nat := 0
  let mut claimPos : Nat := 0
  let mut failures : Array String := #[]
  if effShardCount > 1 then
    let mut sel : Nat := 0
    for j in [:totalAll] do
      if j % effShardCount == effShardIdx then sel := sel + 1
    IO.println s!"CALIBRATE_SHARD {effShardIdx}/{effShardCount} total={totalAll} selected={sel}"
    (← IO.getStdout).flush
  for chunk in chunks do
   for spec in chunk do
    let pos := claimPos
    claimPos := claimPos + 1
    if effShardCount > 1 && pos % effShardCount != effShardIdx then
      continue
    selectedCount := selectedCount + 1
    let mut claimVacuous : Bool := false
    for thm in spec.theorems do
      let some info := env.find? thm
        | failures := failures.push s!"{spec.fn}: theorem {thm} not found"
          claimVacuous := true
          continue
      let allowTot := spec.total == some thm || spec.theorems.length > 1
      if let some reason ← liftTermElabM (vacuityError? info.type allowTot) then
        failures := failures.push s!"{spec.fn}: vacuous theorem {thm} ({reason})"
        claimVacuous := true
    let anchorCluster := ownedCluster env extractedLib idx spec.fn
    let anchored := spec.theorems.any fun t => anyReaches idx anchorCluster t
    if !anchored then
      let detail := s!"no claimed theorem depends on {spec.fn}"
      IO.println s!"CALIBRATE_FAIL {spec.fn}: {detail}"
      failures := failures.push s!"{spec.fn}: {detail}"
      continue
    let cluster := claimExtractedClusterFixed env extractedLib idx spec
    let extractedGoals := spec.theorems.filter fun t => anyReaches idx cluster t
    let modelGoals := spec.theorems.filter fun t => !anyReaches idx cluster t
    let mut killedThms : NameSet := {}
    let mut killedLabels : Array String := #[]
    let mut validCount : Nat := 0
    for (label, target, newVal) in generatePerturbationsMulti env idx cluster do
      let remaining := extractedGoals.filter fun t => !killedThms.contains t
      if remaining.isEmpty then break
      tag := tag + 1
      match checkPerturbation env idx tag target newVal remaining with
      | none => continue
      | some broken =>
        validCount := validCount + 1
        totalPerturbations := totalPerturbations + 1
        unless broken.isEmpty do
          killedLabels := killedLabels.push label
          for b in broken do
            killedThms := killedThms.insert b
    unless modelGoals.isEmpty do
      let mut mCluster : Array Name := #[]
      let mut mSeen : NameSet := {}
      for mg in modelGoals do
        for md in modelClusterMulti env proofLibs idx mg do
          if !mSeen.contains md then
            mSeen := mSeen.insert md
            mCluster := mCluster.push md
      for (label, target, newVal) in generatePerturbationsMulti env idx mCluster do
        let remaining := modelGoals.filter fun t => !killedThms.contains t
        if remaining.isEmpty then break
        tag := tag + 1
        match checkPerturbation env idx tag target newVal remaining with
        | none => continue
        | some broken =>
          validCount := validCount + 1
          totalPerturbations := totalPerturbations + 1
          unless broken.isEmpty do
            killedLabels := killedLabels.push ("model:" ++ label)
            for b in broken do
              killedThms := killedThms.insert b
    let survivors := spec.theorems.filter fun t => !killedThms.contains t
    if !claimVacuous && survivors.isEmpty && validCount > 0 then
      IO.println s!"CALIBRATE_OK {spec.fn}: tested={validCount} killed_by={killedLabels.toList}"
    else
      let detail :=
        if claimVacuous then "claim failed structural vacuity check"
        else if validCount == 0 then s!"no well-typed perturbations generated for {spec.fn} (cluster={cluster.toList})"
        else s!"theorem(s) survived all {validCount} perturbations: {survivors}"
      IO.println s!"CALIBRATE_FAIL {spec.fn}: {detail}"
      if !claimVacuous then
        failures := failures.push s!"{spec.fn}: {detail}"
    (← IO.getStdout).flush
  IO.println s!"CALIBRATE_SUMMARY claims={selectedCount} perturbations={totalPerturbations} failures={failures.size}"
  (← IO.getStdout).flush
  unless failures.isEmpty do
    throwError "in-Lean calibration failed ({failures.size} failure(s)):
{"
".intercalate failures.toList}"


private def calSpecs_0 : List ClaimSpec := [
  { fn := `writfold_core.native.read.contract, theorems := [`Writfold.Core.Conform.contract_implements], total := some `Writfold.Core.Conform.contract_implements },
  { fn := `writfold_core.native.read.extent, theorems := [`Writfold.Core.Conform.extent_implements], total := some `Writfold.Core.Conform.extent_implements },
  { fn := `writfold_core.native.read.admit, theorems := [`Writfold.Core.Conform.read_admit_implements], total := some `Writfold.Core.Conform.read_admit_implements },
  { fn := `writfold_core.native.policy.judge, theorems := [`Writfold.Core.Conform.site_judge_implements], total := some `Writfold.Core.Conform.site_judge_implements },
  { fn := `writfold_core.native.policy.escalate, theorems := [`Writfold.Core.Conform.escalate_implements], total := some `Writfold.Core.Conform.escalate_implements },
  { fn := `writfold_core.native.policy.prerequisite, theorems := [`Writfold.Core.Conform.prerequisite_implements], total := some `Writfold.Core.Conform.prerequisite_implements },
  { fn := `writfold_core.native.policy.need, theorems := [`Writfold.Core.Conform.policy_need_implements], total := some `Writfold.Core.Conform.policy_need_implements },
  { fn := `writfold_core.native.policy.host_satisfiable, theorems := [`Writfold.Core.Conform.host_satisfiable_implements, `Writfold.Core.Conform.host_satisfiable_loop_spec], total := some `Writfold.Core.Conform.host_satisfiable_implements },
  { fn := `writfold_core.guard.checkpoint.checkpoint_fresh, theorems := [`Writfold.Core.Conform.checkpoint_loop_spec, `Writfold.Core.Conform.checkpoint_fresh_implements], total := some `Writfold.Core.Conform.checkpoint_fresh_implements },
  { fn := `writfold_core.rulescope.kind.kind_fact, theorems := [`Writfold.Core.Conform.kind_loop_spec, `Writfold.Core.Conform.kind_fact_implements], total := some `Writfold.Core.Conform.kind_fact_implements },
  { fn := `writfold_core.rulescope.kind.in_kind_scope, theorems := [`Writfold.Core.Conform.in_kind_scope_implements], total := some `Writfold.Core.Conform.in_kind_scope_implements },
  { fn := `writfold_core.native.splice.occurs, theorems := [`Writfold.Core.Conform.splice_occurs_loop_spec, `Writfold.Core.Conform.splice_occurs_spec], total := some `Writfold.Core.Conform.splice_occurs_spec },
  { fn := `writfold_core.native.splice.locate, theorems := [`Writfold.Core.Conform.splice_locate_spec], total := some `Writfold.Core.Conform.splice_locate_spec },
  { fn := `writfold_core.native.splice.copy, theorems := [`Writfold.Core.Conform.splice_copy_spec, `Writfold.Core.Conform.splice_copy_total], total := some `Writfold.Core.Conform.splice_copy_total },
  { fn := `writfold_core.native.splice.fresh, theorems := [`Writfold.Core.Conform.splice_fresh_spec], total := some `Writfold.Core.Conform.splice_fresh_spec },
  { fn := `writfold_core.native.splice.batch.create, theorems := [`Writfold.Core.Conform.create_implements], total := some `Writfold.Core.Conform.create_implements },
  { fn := `writfold_core.native.splice.batch.all_known, theorems := [`Writfold.Core.Conform.batch_all_known_loop_spec, `Writfold.Core.Conform.batch_all_known_spec], total := some `Writfold.Core.Conform.batch_all_known_spec },
  { fn := `writfold_core.native.splice.batch.apply_all, theorems := [`Writfold.Core.Conform.batch_step_spec, `Writfold.Core.Conform.apply_all_loop_spec, `Writfold.Core.Conform.apply_all_implements], total := some `Writfold.Core.Conform.apply_all_implements },
  { fn := `writfold_core.native.attempt.found, theorems := [`Writfold.Core.Conform.attempt_found_implements], total := some `Writfold.Core.Conform.attempt_found_implements },
  { fn := `writfold_core.native.attempt.close, theorems := [`Writfold.Core.Conform.attempt_close_implements, `Writfold.Core.Conform.attempt_close_total], total := some `Writfold.Core.Conform.attempt_close_total },
  { fn := `writfold_core.native.attempt.may_continue, theorems := [`Writfold.Core.Conform.attempt_may_continue_implements, `Writfold.Core.Conform.attempt_may_continue_total], total := some `Writfold.Core.Conform.attempt_may_continue_total },
  { fn := `writfold_core.native.fleet.admit, theorems := [`Writfold.Core.Conform.fleet_admit_implements], total := some `Writfold.Core.Conform.fleet_admit_implements },
  { fn := `writfold_core.native.fleet.fresh, theorems := [`Writfold.Core.Conform.fleet_fresh_implements], total := some `Writfold.Core.Conform.fleet_fresh_implements },
  { fn := `writfold_core.native.fleet.adopt, theorems := [`Writfold.Core.Conform.fleet_adopt_implements], total := some `Writfold.Core.Conform.fleet_adopt_implements },
  { fn := `writfold_core.native.fleet.taking, theorems := [`Writfold.Core.Conform.fleet_taking_implements, `Writfold.Core.Conform.fleet_taking_total], total := some `Writfold.Core.Conform.fleet_taking_total },
  { fn := `writfold_core.native.fleet.writes, theorems := [`Writfold.Core.Conform.fleet_writes_implements], total := some `Writfold.Core.Conform.fleet_writes_implements },
  { fn := `writfold_core.crawl.unexpired, theorems := [`Writfold.Core.Conform.crawl_unexpired_implements, `Writfold.Core.Conform.crawl_unexpired_total], total := some `Writfold.Core.Conform.crawl_unexpired_total },
  { fn := `writfold_core.crawl.action, theorems := [`Writfold.Core.Conform.crawl_action_implements], total := some `Writfold.Core.Conform.crawl_action_implements },
  { fn := `writfold_core.crawl.seen, theorems := [`Writfold.Core.Conform.crawl_seen_implements], total := some `Writfold.Core.Conform.crawl_seen_implements },
  { fn := `writfold_core.crawl.publish, theorems := [`Writfold.Core.Conform.crawl_publish_implements], total := some `Writfold.Core.Conform.crawl_publish_implements },
  { fn := `writfold_core.crawl.stored, theorems := [`Writfold.Core.Conform.crawl_stored_implements, `Writfold.Core.Conform.crawl_cite_resolves_to_fetched], total := some `Writfold.Core.Conform.crawl_stored_implements },
  { fn := `writfold_core.crawl.worse, theorems := [`Writfold.Core.Conform.crawl_worse_implements], total := some `Writfold.Core.Conform.crawl_worse_implements },
  { fn := `writfold_core.crawl.exit, theorems := [`Writfold.Core.Conform.crawl_exit_loop_spec, `Writfold.Core.Conform.crawl_exit_implements], total := some `Writfold.Core.Conform.crawl_exit_implements },
  { fn := `writfold_core.crawl.robots, theorems := [`Writfold.Core.Conform.crawl_robots_implements], total := some `Writfold.Core.Conform.crawl_robots_implements },
  { fn := `writfold_core.crawl.follow, theorems := [`Writfold.Core.Conform.crawl_follow_implements], total := some `Writfold.Core.Conform.crawl_follow_implements },
  { fn := `writfold_core.crawl.within, theorems := [`Writfold.Core.Conform.crawl_within_implements], total := some `Writfold.Core.Conform.crawl_within_implements },
  { fn := `writfold_core.native.grants.allows, theorems := [`Writfold.Core.Conform.allows_implements], total := some `Writfold.Core.Conform.allows_implements },
  { fn := `writfold_core.native.grants.meet, theorems := [`Writfold.Core.Conform.meet_implements], total := some `Writfold.Core.Conform.meet_implements },
  { fn := `writfold_core.native.grants.child, theorems := [`Writfold.Core.Conform.child_implements], total := some `Writfold.Core.Conform.child_implements },
  { fn := `writfold_core.native.grants.lend, theorems := [`Writfold.Core.Conform.lend_implements], total := some `Writfold.Core.Conform.lend_implements },
]

private def calSpecs_1 : List ClaimSpec := [
  { fn := `writfold_core.native.grants.give_back, theorems := [`Writfold.Core.Conform.give_back_implements], total := some `Writfold.Core.Conform.give_back_implements },
  { fn := `writfold_core.native.grants.askable_child, theorems := [`Writfold.Core.Conform.askable_child_implements], total := some `Writfold.Core.Conform.askable_child_implements },
  { fn := `writfold_core.native.grants.request_within, theorems := [`Writfold.Core.Conform.request_within_implements], total := some `Writfold.Core.Conform.request_within_implements },
  { fn := `writfold_core.native.grants.within, theorems := [`Writfold.Core.Conform.within_implements], total := some `Writfold.Core.Conform.within_implements },
  { fn := `writfold_core.native.grants.effect_of, theorems := [`Writfold.Core.Conform.effect_of_implements], total := some `Writfold.Core.Conform.effect_of_implements },
  { fn := `writfold_core.native.mail.route, theorems := [`Writfold.Core.Conform.route_implements], total := some `Writfold.Core.Conform.route_implements },
  { fn := `writfold_core.native.mail.at_end, theorems := [`Writfold.Core.Conform.at_end_implements], total := some `Writfold.Core.Conform.at_end_implements },
  { fn := `writfold_core.native.run.admit, theorems := [`Writfold.Core.Conform.run_admit_implements], total := some `Writfold.Core.Conform.run_admit_implements },
  { fn := `writfold_core.native.run.with_work, theorems := [`Writfold.Core.Conform.run_with_work_implements], total := some `Writfold.Core.Conform.run_with_work_implements },
  { fn := `writfold_core.native.run.gate_plan, theorems := [`Writfold.Core.Conform.gate_plan_implements], total := some `Writfold.Core.Conform.gate_plan_implements },
  { fn := `writfold_core.native.run.attribute, theorems := [`Writfold.Core.Conform.attribute_implements], total := some `Writfold.Core.Conform.attribute_implements },
  { fn := `writfold_core.native.run.violates, theorems := [`Writfold.Core.Conform.violates_spec], total := some `Writfold.Core.Conform.violates_spec },
  { fn := `writfold_core.native.run.could, theorems := [`Writfold.Core.Conform.could_implements], total := some `Writfold.Core.Conform.could_implements },
  { fn := `writfold_core.native.run.credits, theorems := [`Writfold.Core.Conform.credits_implements], total := some `Writfold.Core.Conform.credits_implements },
  { fn := `writfold_core.native.retry.backoff, theorems := [`Writfold.Core.Conform.retry_backoff_implements], total := some `Writfold.Core.Conform.retry_backoff_implements },
  { fn := `writfold_core.native.retry.safe_status, theorems := [`Writfold.Core.Conform.retry_safe_status_implements], total := some `Writfold.Core.Conform.retry_safe_status_implements },
  { fn := `writfold_core.native.retry.admit, theorems := [`Writfold.Core.Conform.retry_admit_implements], total := some `Writfold.Core.Conform.retry_admit_implements },
  { fn := `writfold_core.native.receipt.cover, theorems := [`Writfold.Core.Conform.cover_implements], total := some `Writfold.Core.Conform.cover_implements },
  { fn := `writfold_core.native.receipt.saw, theorems := [`Writfold.Core.Conform.saw_implements], total := some `Writfold.Core.Conform.saw_implements },
  { fn := `writfold_core.native.receipt.search_cover, theorems := [`Writfold.Core.Conform.search_cover_implements], total := some `Writfold.Core.Conform.search_cover_implements },
  { fn := `writfold_core.native.receipt.report, theorems := [`Writfold.Core.Conform.report_implements], total := some `Writfold.Core.Conform.report_implements },
  { fn := `writfold_core.native.receipt.report_cut, theorems := [`Writfold.Core.Conform.report_cut_implements], total := some `Writfold.Core.Conform.report_cut_implements },
  { fn := `writfold_core.native.receipt.search_saw, theorems := [`Writfold.Core.Conform.search_saw_implements], total := some `Writfold.Core.Conform.search_saw_implements },
  { fn := `writfold_core.native.commit.governing, theorems := [`Writfold.Core.Conform.commit_governing_implements], total := some `Writfold.Core.Conform.commit_governing_implements },
  { fn := `writfold_core.native.approval.grantable, theorems := [`Writfold.Core.Conform.approval_grantable_implements], total := some `Writfold.Core.Conform.approval_grantable_implements },
  { fn := `writfold_core.native.approval.within, theorems := [`Writfold.Core.Conform.approval_within_implements, `Writfold.Core.Conform.approval_within_loop_spec], total := some `Writfold.Core.Conform.approval_within_implements },
  { fn := `writfold_core.native.approval.covered, theorems := [`Writfold.Core.Conform.approval_covered_implements], total := some `Writfold.Core.Conform.approval_covered_implements },
  { fn := `writfold_core.native.approval.covers_folders, theorems := [`Writfold.Core.Conform.approval_covers_folders_implements, `Writfold.Core.Conform.approval_covers_folders_loop_spec], total := some `Writfold.Core.Conform.approval_covers_folders_implements },
  { fn := `writfold_core.native.approval.named, theorems := [`Writfold.Core.Conform.approval_named_implements, `Writfold.Core.Conform.approval_named_loop_spec], total := some `Writfold.Core.Conform.approval_named_implements },
  { fn := `writfold_core.native.approval.covers_hosts, theorems := [`Writfold.Core.Conform.approval_covers_hosts_implements, `Writfold.Core.Conform.approval_covers_hosts_loop_spec], total := some `Writfold.Core.Conform.approval_covers_hosts_implements },
  { fn := `writfold_core.native.approval.declared, theorems := [`Writfold.Core.Conform.approval_declared_implements], total := some `Writfold.Core.Conform.approval_declared_implements },
  { fn := `writfold_core.native.approval.work.workable, theorems := [`Writfold.Core.Conform.approval_workable_implements], total := some `Writfold.Core.Conform.approval_workable_implements },
  { fn := `writfold_core.native.approval.work.grants_work, theorems := [`Writfold.Core.Conform.approval_grants_work_implements], total := some `Writfold.Core.Conform.approval_grants_work_implements },
  { fn := `writfold_core.native.approval.work.in_work, theorems := [`Writfold.Core.Conform.approval_in_work_implements], total := some `Writfold.Core.Conform.approval_in_work_implements },
  { fn := `writfold_core.native.approval.work.covers_work, theorems := [`Writfold.Core.Conform.approval_covers_work_implements, `Writfold.Core.Conform.approval_covers_work_loop_spec], total := some `Writfold.Core.Conform.approval_covers_work_implements },
  { fn := `writfold_core.native.approval.session_rungs, theorems := [`Writfold.Core.Conform.approval_session_rungs_implements], total := some `Writfold.Core.Conform.approval_session_rungs_implements },
  { fn := `writfold_core.native.approval.child_rungs, theorems := [`Writfold.Core.Conform.approval_child_rungs_implements], total := some `Writfold.Core.Conform.approval_child_rungs_implements },
  { fn := `writfold_core.native.commit.covers, theorems := [`Writfold.Core.Conform.commit_covers_implements], total := some `Writfold.Core.Conform.commit_covers_implements },
  { fn := `writfold_core.native.commit.paths_flaw, theorems := [`Writfold.Core.Conform.commit_paths_implements, `Writfold.Core.Conform.commit_paths_loop_spec], total := some `Writfold.Core.Conform.commit_paths_implements },
  { fn := `writfold_core.native.commit.branch_flaw, theorems := [`Writfold.Core.Conform.commit_branch_implements], total := some `Writfold.Core.Conform.commit_branch_implements },
]

private def calSpecs_2 : List ClaimSpec := [
  { fn := `writfold_core.native.commit.answered, theorems := [`Writfold.Core.Conform.commit_answered_implements], total := some `Writfold.Core.Conform.commit_answered_implements },
  { fn := `writfold_core.native.commit.judged, theorems := [`Writfold.Core.Conform.commit_judged_implements], total := some `Writfold.Core.Conform.commit_judged_implements },
  { fn := `writfold_core.native.commit.admit, theorems := [`Writfold.Core.Conform.commit_admit_implements], total := some `Writfold.Core.Conform.commit_admit_implements },
  { fn := `writfold_core.native.report.sendable, theorems := [`Writfold.Core.Conform.report_sendable_implements], total := some `Writfold.Core.Conform.report_sendable_implements },
  { fn := `writfold_core.native.provider.holds, theorems := [`Writfold.Core.Conform.provider_holds_spec], total := some `Writfold.Core.Conform.provider_holds_spec },
  { fn := `writfold_core.native.provider.attach, theorems := [`Writfold.Core.Conform.provider_attach_implements], total := some `Writfold.Core.Conform.provider_attach_implements },
  { fn := `writfold_core.native.provider.goes, theorems := [`Writfold.Core.Conform.provider_goes_implements], total := some `Writfold.Core.Conform.provider_goes_implements },
  { fn := `writfold_core.native.provider.slash, theorems := [`Writfold.Core.Conform.provider_slash_spec], total := some `Writfold.Core.Conform.provider_slash_spec },
  { fn := `writfold_core.native.provider.heads, theorems := [`Writfold.Core.Conform.provider_heads_spec, `Writfold.Core.Conform.provider_heads_total], total := some `Writfold.Core.Conform.provider_heads_total },
  { fn := `writfold_core.native.provider.find, theorems := [`Writfold.Core.Conform.provider_find_spec, `Writfold.Core.Conform.provider_find_total], total := some `Writfold.Core.Conform.provider_find_total },
  { fn := `writfold_core.native.provider.rest, theorems := [`Writfold.Core.Conform.provider_rest_spec], total := some `Writfold.Core.Conform.provider_rest_spec },
  { fn := `writfold_core.native.provider.split, theorems := [`Writfold.Core.Conform.provider_split_implements], total := some `Writfold.Core.Conform.provider_split_implements },
  { fn := `writfold_core.native.provider.show, theorems := [`Writfold.Core.Conform.provider_show_implements], total := none },
  { fn := `writfold_core.native.provider.short, theorems := [`Writfold.Core.Conform.provider_short_implements], total := none },
  { fn := `writfold_core.native.authority.rank, theorems := [`Writfold.Core.Conform.authority_rank_implements], total := some `Writfold.Core.Conform.authority_rank_implements },
  { fn := `writfold_core.native.authority.far, theorems := [`Writfold.Core.Conform.authority_far_implements], total := some `Writfold.Core.Conform.authority_far_implements },
  { fn := `writfold_core.native.authority.number, theorems := [`Writfold.Core.Conform.authority_number_implements], total := some `Writfold.Core.Conform.authority_number_implements },
  { fn := `writfold_core.native.authority.act_of, theorems := [`Writfold.Core.Conform.authority_act_of_implements], total := some `Writfold.Core.Conform.authority_act_of_implements },
  { fn := `writfold_core.native.authority.Said.impl.word, theorems := [`Writfold.Core.Conform.authority_word_implements, `Writfold.Core.Conform.authority_scope_implements], total := some `Writfold.Core.Conform.authority_word_implements },
  { fn := `writfold_core.native.authority.Said.impl.by, theorems := [`Writfold.Core.Conform.authority_by_implements], total := some `Writfold.Core.Conform.authority_by_implements },
  { fn := `writfold_core.native.authority.own_file, theorems := [`Writfold.Core.Conform.authority_own_file_implements], total := some `Writfold.Core.Conform.authority_own_file_implements },
  { fn := `writfold_core.native.authority.project, theorems := [`Writfold.Core.Conform.authority_project_implements], total := some `Writfold.Core.Conform.authority_project_implements },
  { fn := `writfold_core.native.authority.rule, theorems := [`Writfold.Core.Conform.authority_rule_implements], total := some `Writfold.Core.Conform.authority_rule_implements },
  { fn := `writfold_core.native.authority.reserved, theorems := [`Writfold.Core.Conform.authority_reserved_implements], total := some `Writfold.Core.Conform.authority_reserved_implements },
  { fn := `writfold_core.native.authority.mode, theorems := [`Writfold.Core.Conform.authority_mode_implements], total := some `Writfold.Core.Conform.authority_mode_implements },
  { fn := `writfold_core.native.authority.answer.answer, theorems := [`Writfold.Core.Conform.authority_answer_implements, `Writfold.Core.Conform.authority_first_loop_spec, `Writfold.Core.Conform.authority_first_implements, `Writfold.Core.Conform.authority_beginning_implements], total := some `Writfold.Core.Conform.authority_answer_implements },
  { fn := `writfold_core.native.authority.child.attenuate, theorems := [`Writfold.Core.Conform.authority_attenuate_implements, `Writfold.Core.Conform.authority_attenuate_loop_spec, `Writfold.Core.Conform.childSaid_length, `Writfold.Core.Conform.childSaid_length_unlent], total := some `Writfold.Core.Conform.authority_attenuate_implements },
  { fn := `writfold_core.native.authority.child.fits_twice, theorems := [`Writfold.Core.Conform.authority_fits_twice_implements], total := some `Writfold.Core.Conform.authority_fits_twice_implements },
  { fn := `writfold_core.native.authority.child.among, theorems := [`Writfold.Core.Conform.authority_among_implements, `Writfold.Core.Conform.authority_among_loop_spec], total := some `Writfold.Core.Conform.authority_among_implements },
  { fn := `writfold_core.native.authority.free.implied_act, theorems := [`Writfold.Core.Conform.authority_implied_act_implements, `Writfold.Core.Conform.authority_implied_act_loop_spec], total := some `Writfold.Core.Conform.authority_implied_act_implements },
  { fn := `writfold_core.native.authority.decide.covers, theorems := [`Writfold.Core.Conform.authority_covers_implements], total := some `Writfold.Core.Conform.authority_covers_implements },
  { fn := `writfold_core.native.authority.decide.strength, theorems := [`Writfold.Core.Conform.authority_strength_implements], total := some `Writfold.Core.Conform.authority_strength_implements },
  { fn := `writfold_core.native.authority.decide.decide, theorems := [`Writfold.Core.Conform.authority_decide_implements], total := some `Writfold.Core.Conform.authority_decide_implements },
  { fn := `writfold_core.native.authority.decide.permit, theorems := [`Writfold.Core.Conform.authority_permit_implements, `Writfold.Core.Conform.authority_must_loop_spec, `Writfold.Core.Conform.authority_would_loop_spec], total := some `Writfold.Core.Conform.authority_permit_implements },
  { fn := `writfold_core.native.authority.answer.first, theorems := [`Writfold.Core.Conform.authority_first_implements, `Writfold.Core.Conform.authority_first_loop_spec], total := some `Writfold.Core.Conform.authority_first_implements },
  { fn := `writfold_core.native.authority.decide.strongest, theorems := [`Writfold.Core.Conform.authority_strongest_implements, `Writfold.Core.Conform.authority_strongest_loop_spec], total := some `Writfold.Core.Conform.authority_strongest_implements },
  { fn := `writfold_core.native.authority.decide.under, theorems := [`Writfold.Core.Conform.authority_under_implements], total := some `Writfold.Core.Conform.authority_under_implements },
  { fn := `writfold_core.native.authority.decide.word_of, theorems := [`Writfold.Core.Conform.authority_word_of_implements], total := some `Writfold.Core.Conform.authority_word_of_implements },
  { fn := `writfold_core.native.authority.decide.step, theorems := [`Writfold.Core.Conform.authority_step_implements], total := some `Writfold.Core.Conform.authority_step_implements },
  { fn := `writfold_core.native.authority.decide.settled, theorems := [`Writfold.Core.Conform.authority_settled_implements], total := some `Writfold.Core.Conform.authority_settled_implements },
]

private def calSpecs_3 : List ClaimSpec := [
  { fn := `writfold_core.native.authority.decide.none_of, theorems := [`Writfold.Core.Conform.authority_none_of_implements, `Writfold.Core.Conform.authority_none_of_loop_spec], total := some `Writfold.Core.Conform.authority_none_of_implements },
  { fn := `writfold_core.native.authority.free.free_run, theorems := [`Writfold.Core.Conform.authority_free_run_implements], total := some `Writfold.Core.Conform.authority_free_run_implements },
  { fn := `writfold_core.native.authority.free.might, theorems := [`Writfold.Core.Conform.authority_might_implements], total := some `Writfold.Core.Conform.authority_might_implements },
  { fn := `writfold_core.native.authority.free.implies, theorems := [`Writfold.Core.Conform.authority_implies_implements, `Writfold.Core.Conform.authority_implies_loop_spec, `Writfold.Core.Conform.authority_implied_implements], total := some `Writfold.Core.Conform.authority_implies_implements },
  { fn := `writfold_core.native.authority.free.bars, theorems := [`Writfold.Core.Conform.authority_bars_implements, `Writfold.Core.Conform.authority_bars_loop_spec, `Writfold.Core.Conform.authority_implies_eq], total := some `Writfold.Core.Conform.authority_bars_implements },
  { fn := `writfold_core.native.authority.decide.barred, theorems := [`Writfold.Core.Conform.authority_barred_implements, `Writfold.Core.Conform.authority_barred_tail], total := some `Writfold.Core.Conform.authority_barred_implements },
  { fn := `writfold_core.native.web.allowed, theorems := [`Writfold.Core.Conform.web_allowed_implements], total := some `Writfold.Core.Conform.web_allowed_implements },
  { fn := `writfold_core.native.web.covers, theorems := [`Writfold.Core.Conform.web_covers_implements], total := some `Writfold.Core.Conform.web_covers_implements },
  { fn := `writfold_core.native.web.saw, theorems := [`Writfold.Core.Conform.web_saw_implements], total := some `Writfold.Core.Conform.web_saw_implements },
  { fn := `writfold_core.native.admit, theorems := [`Writfold.Core.Conform.admit_implements], total := some `Writfold.Core.Conform.admit_implements },
  { fn := `writfold_core.native.turn.step, theorems := [`Writfold.Core.Conform.step_implements, `Writfold.Core.Conform.turn_asking_spec], total := some `Writfold.Core.Conform.step_implements },
  { fn := `writfold_core.native.turn.carried, theorems := [`Writfold.Core.Conform.turn_carried_implements], total := some `Writfold.Core.Conform.turn_carried_implements },
  { fn := `writfold_core.native.turn.stop, theorems := [`Writfold.Core.Conform.turn_stop_spec], total := some `Writfold.Core.Conform.turn_stop_spec },
  { fn := `writfold_core.native.approval.standing, theorems := [`Writfold.Core.Conform.approval_standing_implements], total := some `Writfold.Core.Conform.approval_standing_implements },
  { fn := `writfold_core.native.approval.effective, theorems := [`Writfold.Core.Conform.approval_effective_implements], total := some `Writfold.Core.Conform.approval_effective_implements },
  { fn := `writfold_core.native.approval.project_ok, theorems := [`Writfold.Core.Conform.approval_project_ok_implements], total := some `Writfold.Core.Conform.approval_project_ok_implements },
  { fn := `writfold_core.native.approval.decision, theorems := [`Writfold.Core.Conform.approval_decision_implements], total := some `Writfold.Core.Conform.approval_decision_implements },
  { fn := `writfold_core.native.approval.need, theorems := [`Writfold.Core.Conform.approval_need_implements, `Writfold.Core.Conform.approval_need_loop_spec], total := some `Writfold.Core.Conform.approval_need_implements },
  { fn := `writfold_core.native.approval.settle, theorems := [`Writfold.Core.Conform.approval_settle_implements], total := some `Writfold.Core.Conform.approval_settle_implements },
  { fn := `writfold_core.native.approval.prefix, theorems := [`Writfold.Core.Conform.approval_prefix_implements, `Writfold.Core.Conform.approval_prefix_loop_spec], total := some `Writfold.Core.Conform.approval_prefix_implements },
  { fn := `writfold_core.native.approval.covers, theorems := [`Writfold.Core.Conform.approval_covers_implements, `Writfold.Core.Conform.approval_covers_total], total := some `Writfold.Core.Conform.approval_covers_total },
  { fn := `writfold_core.native.approval.met_after, theorems := [`Writfold.Core.Conform.approval_met_after_implements], total := some `Writfold.Core.Conform.approval_met_after_implements },
  { fn := `writfold_core.native.approval.approve, theorems := [`Writfold.Core.Conform.approval_approve_implements], total := some `Writfold.Core.Conform.approval_approve_implements },
  { fn := `writfold_core.native.approval.renew, theorems := [`Writfold.Core.Conform.approval_renew_implements], total := some `Writfold.Core.Conform.approval_renew_implements },
  { fn := `writfold_core.native.approval.settled, theorems := [`Writfold.Core.Conform.approval_settled_implements], total := some `Writfold.Core.Conform.approval_settled_implements },
  { fn := `writfold_core.native.compact.is_output, theorems := [`Writfold.Core.Conform.compact_is_output_spec], total := some `Writfold.Core.Conform.compact_is_output_spec },
  { fn := `writfold_core.native.compact.cut_at, theorems := [`Writfold.Core.Conform.compact_cut_at_spec], total := some `Writfold.Core.Conform.compact_cut_at_spec },
  { fn := `writfold_core.native.compact.due, theorems := [`Writfold.Core.Conform.compact_due_spec], total := some `Writfold.Core.Conform.compact_due_spec },
  { fn := `writfold_core.native.compact.plan, theorems := [`Writfold.Core.Conform.compact_plan_spec], total := some `Writfold.Core.Conform.compact_plan_spec },
  { fn := `writfold_core.native.session.opening, theorems := [`Writfold.Core.Conform.session_opening_spec], total := some `Writfold.Core.Conform.session_opening_spec },
  { fn := `writfold_core.native.instructions.is_agents, theorems := [`Writfold.Core.Conform.instructions_is_agents_spec], total := some `Writfold.Core.Conform.instructions_is_agents_spec },
  { fn := `writfold_core.native.instructions.has_agents, theorems := [`Writfold.Core.Conform.instructions_has_agents_spec], total := some `Writfold.Core.Conform.instructions_has_agents_spec },
  { fn := `writfold_core.native.instructions.has, theorems := [`Writfold.Core.Conform.instructions_has_spec], total := some `Writfold.Core.Conform.instructions_has_spec },
  { fn := `writfold_core.native.instructions.placed, theorems := [`Writfold.Core.Conform.instructions_placed_spec], total := some `Writfold.Core.Conform.instructions_placed_spec },
  { fn := `writfold_core.native.instructions.fits, theorems := [`Writfold.Core.Conform.instructions_fits_spec], total := some `Writfold.Core.Conform.instructions_fits_spec },
  { fn := `writfold_core.native.instructions.judge, theorems := [`Writfold.Core.Conform.instructions_judge_spec], total := some `Writfold.Core.Conform.instructions_judge_spec },
  { fn := `writfold_core.native.instructions.plan, theorems := [`Writfold.Core.Conform.instructions_plan_spec], total := some `Writfold.Core.Conform.instructions_plan_spec },
  { fn := `writfold_core.native.budget.none, theorems := [`Writfold.Core.Conform.budget_none_spec], total := some `Writfold.Core.Conform.budget_none_spec },
  { fn := `writfold_core.native.budget.child, theorems := [`Writfold.Core.Conform.budget_child_spec], total := some `Writfold.Core.Conform.budget_child_spec },
  { fn := `writfold_core.native.budget.share, theorems := [`Writfold.Core.Conform.budget_share_spec], total := some `Writfold.Core.Conform.budget_share_spec },
]

private def calSpecs_4 : List ClaimSpec := [
  { fn := `writfold_core.native.budget.spend, theorems := [`Writfold.Core.Conform.budget_spend_spec], total := some `Writfold.Core.Conform.budget_spend_spec },
  { fn := `writfold_core.native.budget.refund, theorems := [`Writfold.Core.Conform.budget_refund_spec], total := some `Writfold.Core.Conform.budget_refund_spec },
  { fn := `writfold_core.native.batch.step, theorems := [`Writfold.Core.Conform.batch_step_implements], total := some `Writfold.Core.Conform.batch_step_implements },
  { fn := `writfold_core.native.batch.empty, theorems := [`Writfold.Core.Conform.batch_empty_spec], total := some `Writfold.Core.Conform.batch_empty_spec },
  { fn := `writfold_core.native.batch.put, theorems := [`Writfold.Core.Conform.batch_put_spec, `Writfold.Core.Conform.batch_put_total], total := some `Writfold.Core.Conform.batch_put_total },
  { fn := `writfold_core.native.batch.open, theorems := [`Writfold.Core.Conform.batch_open_spec], total := some `Writfold.Core.Conform.batch_open_spec },
  { fn := `writfold_core.native.batch.delegate, theorems := [`Writfold.Core.Conform.batch_delegate_spec], total := none },
  { fn := `writfold_core.native.batch.call, theorems := [`Writfold.Core.Conform.batch_call_spec], total := some `Writfold.Core.Conform.batch_call_spec },
  { fn := `writfold_core.native.batch.next, theorems := [`Writfold.Core.Conform.batch_next_spec], total := some `Writfold.Core.Conform.batch_next_spec },
  { fn := `writfold_core.native.batch.interrupt, theorems := [`Writfold.Core.Conform.batch_interrupt_spec], total := some `Writfold.Core.Conform.batch_interrupt_spec },
  { fn := `writfold_core.native.called, theorems := [`Writfold.Core.Conform.called_loop_spec, `Writfold.Core.Conform.called_implements], total := some `Writfold.Core.Conform.called_implements },
  { fn := `writfold_core.bind.answered_from, theorems := [`Writfold.Core.Bind.answered_from_loop_spec, `Writfold.Core.Bind.answered_from_total], total := some `Writfold.Core.Bind.answered_from_total },
  { fn := `writfold_core.bind.answers, theorems := [`Writfold.Core.Bind.answers_any, `Writfold.Core.Bind.answers_spec, `Writfold.Core.Bind.named_need_iff, `Writfold.Core.Bind.other_never_answers, `Writfold.Core.Bind.unbound_never_answers, `Writfold.Core.Conform.answers_implements], total := some `Writfold.Core.Bind.answers_spec },
  { fn := `writfold_core.bind.answered, theorems := [`Writfold.Core.Bind.answered_spec, `Writfold.Core.Bind.answered_iff, `Writfold.Core.Bind.answeredB_skip, `Writfold.Core.Bind.answered_unrelated, `Writfold.Core.Bind.bound_supported_iff, `Writfold.Core.Conform.answered_implements], total := some `Writfold.Core.Bind.answered_spec },
  { fn := `writfold_core.bind.answered_under, theorems := [`Writfold.Core.Bind.answered_under_loop_spec, `Writfold.Core.Bind.answered_under_spec, `Writfold.Core.Bind.answered_under_total, `Writfold.Core.Bind.takes_all_unchanged, `Writfold.Core.Bind.answered_under_narrows, `Writfold.Core.Bind.untaken_never_answers, `Writfold.Core.Bind.check_only_needs_check, `Writfold.Core.Bind.answered_under_never_widens, `Writfold.Core.Conform.answered_under_implements, `Writfold.Core.Conform.bind_other_never_answers], total := some `Writfold.Core.Bind.answered_under_total },
  { fn := `writfold_core.bind.need, theorems := [`Writfold.Core.Bind.need_spec, `Writfold.Core.Bind.need_without_default, `Writfold.Core.Bind.own_default_narrows, `Writfold.Core.Bind.own_default_keeps_named, `Writfold.Core.Conform.need_implements], total := some `Writfold.Core.Bind.need_spec },
  { fn := `writfold_core.bind.relate, theorems := [`Writfold.Core.Bind.relate_spec, `Writfold.Core.Bind.other_item_never_answers, `Writfold.Core.Bind.named_needs_naming, `Writfold.Core.Conform.relate_implements], total := some `Writfold.Core.Bind.relate_spec },
  { fn := `writfold_core.bind.takes, theorems := [`Writfold.Core.Bind.takes_spec, `Writfold.Core.Conform.takes_implements], total := some `Writfold.Core.Bind.takes_spec },
  { fn := `writfold_core.bind.item_under, theorems := [`Writfold.Core.Bind.item_under_answered, `Writfold.Core.Bind.item_under_narrows, `Writfold.Core.Bind.item_under_none_found_iff, `Writfold.Core.Bind.item_under_spec, `Writfold.Core.Bind.item_under_supported_iff, `Writfold.Core.Bind.item_under_unanswered], total := some `Writfold.Core.Bind.item_under_spec },
  { fn := `writfold_core.bytes.same, theorems := [`Writfold.Core.same_loop_spec, `Writfold.Core.same_spec], total := some `Writfold.Core.same_spec },
  { fn := `writfold_core.checklist.any_stale, theorems := [`Writfold.Core.Checklist.any_stale_loop_spec, `Writfold.Core.Checklist.any_stale_spec], total := some `Writfold.Core.Checklist.any_stale_spec },
  { fn := `writfold_core.checklist.covered_under, theorems := [`Writfold.Core.Checklist.covered_under_coveredB, `Writfold.Core.Checklist.covered_under_spec, `Writfold.Core.Checklist.not_applicable_rejected_never_covers, `Writfold.Core.Checklist.snapshot_item_needs_snapshot, `Writfold.Core.Checklist.unlisted_item_unchanged], total := some `Writfold.Core.Checklist.covered_under_spec },
  { fn := `writfold_core.checklist.first_owed, theorems := [`Writfold.Core.Checklist.first_owed_loop_spec, `Writfold.Core.Checklist.first_owed_spec], total := some `Writfold.Core.Checklist.first_owed_spec },
  { fn := `writfold_core.checklist.item, theorems := [`Writfold.Core.Checklist.item_covered_iff, `Writfold.Core.Checklist.item_none_found_iff, `Writfold.Core.Checklist.item_spec, `Writfold.Core.Checklist.item_supported_iff], total := some `Writfold.Core.Checklist.item_spec },
  { fn := `writfold_core.checklist.owes, theorems := [`Writfold.Core.Checklist.owes_spec], total := some `Writfold.Core.Checklist.owes_spec },
  { fn := `writfold_core.checklist.stale, theorems := [`Writfold.Core.Checklist.stale_spec], total := some `Writfold.Core.Checklist.stale_spec },
  { fn := `writfold_core.checklist.standing, theorems := [`Writfold.Core.Checklist.standing_met_iff, `Writfold.Core.Checklist.standing_attested_iff, `Writfold.Core.Checklist.standing_never_satisfied, `Writfold.Core.Checklist.standing_spec, `Writfold.Core.Conform.checklist_standing_implements], total := some `Writfold.Core.Checklist.standing_spec },
  { fn := `writfold_core.command.is_help, theorems := [`Writfold.Core.Command.is_help_spec], total := some `Writfold.Core.Command.is_help_spec },
  { fn := `writfold_core.command.named, theorems := [`Writfold.Core.Command.named_loop_spec, `Writfold.Core.Command.named_spec], total := some `Writfold.Core.Command.named_spec },
  { fn := `writfold_core.command.direct.operator, theorems := [`Writfold.Core.Direct.operator_spec, `Writfold.Core.Direct.semicolon_pipe_are_text], total := some `Writfold.Core.Direct.operator_spec },
  { fn := `writfold_core.command.direct.direct, theorems := [`Writfold.Core.Direct.direct_loop_spec, `Writfold.Core.Direct.direct_spec, `Writfold.Core.Direct.direct_program_iff, `Writfold.Core.Direct.operator_is_witness, `Writfold.Core.Direct.sh_c_program, `Writfold.Core.Conform.direct_implements], total := some `Writfold.Core.Direct.direct_spec },
  { fn := `writfold_core.decision.flags, theorems := [`Writfold.Core.Decision.flags_actor_first, `Writfold.Core.Decision.flags_none_iff], total := some `Writfold.Core.Decision.flags_none_iff },
  { fn := `writfold_core.decision.step, theorems := [`Writfold.Core.Conform.decision_step_implements, `Writfold.Core.Conform.decisionStateOf_onto, `Writfold.Core.Decision.accepted_needs_ready_and_actor, `Writfold.Core.Decision.applied_needs_commit, `Writfold.Core.Decision.never_written, `Writfold.Core.Decision.rejected_needs_actor, `Writfold.Core.Decision.step_spec, `Writfold.Core.Decision.superseded_needs_successor, `Writfold.Core.Decision.verified_needs_evidence], total := some `Writfold.Core.Decision.step_spec },
  { fn := `writfold_core.decision.writes, theorems := [`Writfold.Core.Decision.verified_written_only_grounded, `Writfold.Core.Decision.applied_written_only_on_ref, `Writfold.Core.Decision.accepted_written_only_ready, `Writfold.Core.Decision.superseded_written_only_to_successor, `Writfold.Core.Conform.decision_writes_implements, `Writfold.Core.Decision.writes_spec], total := some `Writfold.Core.Decision.writes_spec },
  { fn := `writfold_core.delivery.deciding, theorems := [`Writfold.Core.Delivery.deciding_withdrawn_irrelevant, `Writfold.Core.Conform.placeState_onto, `Writfold.Core.Delivery.deciding_loop_spec, `Writfold.Core.Delivery.deciding_none_after_bound, `Writfold.Core.Delivery.deciding_spec, `Writfold.Core.Conform.delivery_deciding_implements], total := some `Writfold.Core.Delivery.deciding_spec },
  { fn := `writfold_core.delivery.fact, theorems := [`Writfold.Core.Delivery.fact_met_iff_ready], total := none },
  { fn := `writfold_core.delivery.first_unmet, theorems := [`Writfold.Core.Delivery.first_unmet_loop_spec, `Writfold.Core.Delivery.first_unmet_spec], total := some `Writfold.Core.Delivery.first_unmet_spec },
  { fn := `writfold_core.delivery.guard, theorems := [`Writfold.Core.Delivery.guard_withdrawn_irrelevant, `Writfold.Core.Delivery.guard_allow_iff, `Writfold.Core.Delivery.guard_deny_unread, `Writfold.Core.Delivery.guard_spent_never_passes, `Writfold.Core.Delivery.publish_needs_ready, `Writfold.Core.Conform.delivery_guard_implements], total := some `Writfold.Core.Delivery.guard_allow_iff },
  { fn := `writfold_core.delivery.guard_all, theorems := [`Writfold.Core.Delivery.guard_all_loop_spec, `Writfold.Core.Delivery.guard_all_spec, `Writfold.Core.Conform.delivery_guard_all_implements], total := some `Writfold.Core.Delivery.guard_all_spec },
  { fn := `writfold_core.delivery.guard_any, theorems := [`Writfold.Core.Delivery.guard_any_loop_spec, `Writfold.Core.Delivery.guard_any_spec, `Writfold.Core.Conform.delivery_guard_any_implements], total := some `Writfold.Core.Delivery.guard_any_spec },
]

private def calSpecs_5 : List ClaimSpec := [
  { fn := `writfold_core.delivery.postable, theorems := [`Writfold.Core.Delivery.postable_spec, `Writfold.Core.Conform.delivery_postable_implements], total := some `Writfold.Core.Delivery.postable_spec },
  { fn := `writfold_core.delivery.posted, theorems := [`Writfold.Core.Delivery.posted_met_iff, `Writfold.Core.Delivery.posted_never_satisfied, `Writfold.Core.Delivery.posted_spec, `Writfold.Core.Conform.delivery_posted_implements], total := some `Writfold.Core.Delivery.posted_spec },
  { fn := `writfold_core.delivery.ready, theorems := [`Writfold.Core.Delivery.default_accept_is_before, `Writfold.Core.Delivery.accept_only_narrows, `Writfold.Core.Delivery.standing_met_iff, `Writfold.Core.Delivery.empty_never_ready, `Writfold.Core.Delivery.ready_iff, `Writfold.Core.Delivery.waiver_rejected_never_ready, `Writfold.Core.Conform.delivery_ready_implements, `Writfold.Core.Conform.delivery_empty_never_ready], total := some `Writfold.Core.Delivery.ready_iff },
  { fn := `writfold_core.delivery.rechecked, theorems := [`Writfold.Core.Delivery.rechecked_spec, `Writfold.Core.Conform.delivery_rechecked_implements], total := some `Writfold.Core.Delivery.rechecked_spec },
  { fn := `writfold_core.delivery.refused, theorems := [`Writfold.Core.Delivery.refused_iff], total := some `Writfold.Core.Delivery.refused_iff },
  { fn := `writfold_core.delivery.standing, theorems := [`Writfold.Core.Delivery.is_attested_spec, `Writfold.Core.Delivery.is_waived_spec, `Writfold.Core.Delivery.standing_first_unmet, `Writfold.Core.Delivery.standing_loop_spec, `Writfold.Core.Delivery.standing_satisfied_iff, `Writfold.Core.Delivery.standing_spec, `Writfold.Core.Conform.delivery_standing_implements], total := some `Writfold.Core.Delivery.standing_spec },
  { fn := `writfold_core.delivery.unmet, theorems := [`Writfold.Core.Delivery.unmet_spec, `Writfold.Core.Conform.delivery_unmet_implements], total := some `Writfold.Core.Delivery.unmet_spec },
  { fn := `writfold_core.diag.blocks, theorems := [`Writfold.Core.Walk.blocks_iff], total := some `Writfold.Core.Walk.blocks_iff },
  { fn := `writfold_core.find.admit, theorems := [`Writfold.Core.Walk.admit_iff], total := some `Writfold.Core.Walk.admit_iff },
  { fn := `writfold_core.find.among, theorems := [`Writfold.Core.Show.among_loop_spec, `Writfold.Core.Show.among_spec], total := some `Writfold.Core.Show.among_spec },
  { fn := `writfold_core.find.exact_stops, theorems := [`Writfold.Core.Show.exact_stops_spec], total := some `Writfold.Core.Show.exact_stops_spec },
  { fn := `writfold_core.find.context_order, theorems := [`Writfold.Core.Context.loop0_spec, `Writfold.Core.Context.loop1_spec, `Writfold.Core.Context.context_order_spec, `Writfold.Core.Context.context_same_tier, `Writfold.Core.Context.context_stable, `Writfold.Core.Context.context_none_identity, `Writfold.Core.Context.text_tiers_untouched], total := some `Writfold.Core.Context.context_order_spec },
  { fn := `writfold_core.find.strong, theorems := [`Writfold.Core.Context.strong_spec], total := some `Writfold.Core.Context.strong_spec },
  { fn := `writfold_core.find.neighbours, theorems := [`Writfold.Core.Context.neighbours_spec, `Writfold.Core.Context.neighbours_bounded], total := some `Writfold.Core.Context.neighbours_spec },
  { fn := `writfold_core.find.full, theorems := [`Writfold.Core.Walk.full_admits_nothing, `Writfold.Core.Walk.full_spec, `Writfold.Core.Walk.not_full_admits], total := some `Writfold.Core.Walk.full_spec },
  { fn := `writfold_core.find.next_from, theorems := [`Writfold.Core.Find.next_from_loop_spec, `Writfold.Core.Find.next_from_spec], total := some `Writfold.Core.Find.next_from_spec },
  { fn := `writfold_core.find.prefixed, theorems := [`Writfold.Core.Find.prefixed_loop_spec, `Writfold.Core.Find.prefixed_spec], total := some `Writfold.Core.Find.prefixed_spec },
  { fn := `writfold_core.find.query_ok, theorems := [`Writfold.Core.Find.query_ok_spec], total := some `Writfold.Core.Find.query_ok_spec },
  { fn := `writfold_core.find.show, theorems := [`Writfold.Core.Show.limit_prefix, `Writfold.Core.Show.stop_is_prefix, `Writfold.Core.Show.shown_le_limit, `Writfold.Core.Show.shown_once, `Writfold.Core.Show.shown_in_order, `Writfold.Core.Show.shown_passes, `Writfold.Core.Show.shown_first, `Writfold.Core.Show.show_loop_spec, `Writfold.Core.Show.show_spec], total := some `Writfold.Core.Show.show_spec },
  { fn := `writfold_core.find.starts, theorems := [`Writfold.Core.Find.starts_loop_spec, `Writfold.Core.Find.starts_spec], total := some `Writfold.Core.Find.starts_spec },
  { fn := `writfold_core.gate.Standing.met, theorems := [`Writfold.Core.Gate.met_spec, `Writfold.Core.Conform.gate_met_implements], total := some `Writfold.Core.Gate.met_spec },
  { fn := `writfold_core.gate.about, theorems := [`Writfold.Core.Gate.about_spec], total := some `Writfold.Core.Gate.about_spec },
  { fn := `writfold_core.gate.attests, theorems := [`Writfold.Core.Gate.attests_spec], total := some `Writfold.Core.Gate.attests_spec },
  { fn := `writfold_core.gate.bound, theorems := [`Writfold.Core.Gate.unretained_not_bound, `Writfold.Core.Gate.bound_spec], total := some `Writfold.Core.Gate.bound_spec },
  { fn := `writfold_core.gate.current, theorems := [`Writfold.Core.Gate.current_spec], total := some `Writfold.Core.Gate.current_spec },
  { fn := `writfold_core.gate.evidence, theorems := [`Writfold.Core.Gate.evidence_spec], total := some `Writfold.Core.Gate.evidence_spec },
  { fn := `writfold_core.gate.judge, theorems := [`Writfold.Core.Gate.met_only_when_current, `Writfold.Core.Gate.judge_empty_content, `Writfold.Core.Gate.judge_loop_spec, `Writfold.Core.Gate.judge_other_bytes, `Writfold.Core.Gate.judge_satisfied_iff, `Writfold.Core.Gate.judge_spec, `Writfold.Core.Conform.gate_judge_implements], total := some `Writfold.Core.Gate.judge_spec },
  { fn := `writfold_core.gate.newest_bound, theorems := [`Writfold.Core.Gate.newest_bound_loop_spec, `Writfold.Core.Gate.newest_bound_spec, `Writfold.Core.Conform.gate_newest_bound_implements], total := some `Writfold.Core.Gate.newest_bound_spec },
  { fn := `writfold_core.prose.blocking, theorems := [`Writfold.Core.Prose.blocking_loop_spec, `Writfold.Core.Prose.blocking_spec], total := some `Writfold.Core.Prose.blocking_spec },
  { fn := `writfold_core.prose.verdict, theorems := [`Writfold.Core.Prose.advice_never_decides, `Writfold.Core.Prose.verdict_fail_iff, `Writfold.Core.Prose.verdict_perm, `Writfold.Core.Prose.verdict_no_rules_unknown, `Writfold.Core.Prose.verdict_pass_iff, `Writfold.Core.Prose.verdict_spec, `Writfold.Core.Conform.prose_verdict_implements], total := some `Writfold.Core.Prose.verdict_spec },
  { fn := `writfold_core.prose.agrees, theorems := [`Writfold.Core.Prose.agrees_pass_iff_none, `Writfold.Core.Prose.agrees_spec, `Writfold.Core.Prose.agrees_verdict], total := some `Writfold.Core.Prose.agrees_spec },
  { fn := `writfold_core.gate.outcome_kept, theorems := [`Writfold.Core.Gate.kept_all_present_unchanged, `Writfold.Core.Gate.kept_fail_stays_fail, `Writfold.Core.Gate.kept_missing_never_pass, `Writfold.Core.Gate.kept_never_promotes, `Writfold.Core.Gate.kept_none_unchanged, `Writfold.Core.Gate.outcome_kept_spec, `Writfold.Core.Conform.gate_outcome_kept_implements], total := some `Writfold.Core.Gate.outcome_kept_spec },
  { fn := `writfold_core.packet.cut, theorems := [`Writfold.Core.Packet.all_fit_all_selected, `Writfold.Core.Packet.cut_loop_spec, `Writfold.Core.Packet.cut_maximal, `Writfold.Core.Packet.cut_spec, `Writfold.Core.Packet.select_within_budget], total := some `Writfold.Core.Packet.cut_spec },
  { fn := `writfold_core.packet.required_omitted, theorems := [`Writfold.Core.Packet.omitted_counted, `Writfold.Core.Packet.required_omitted_spec, `Writfold.Core.Conform.required_omitted_implements, `Writfold.Core.Conform.packet_omitted_counted], total := some `Writfold.Core.Packet.required_omitted_spec },
  { fn := `writfold_core.packet.complete, theorems := [`Writfold.Core.Packet.complete_iff, `Writfold.Core.Conform.packet_complete_implements, `Writfold.Core.Packet.unread_never_complete, `Writfold.Core.Packet.no_unread_unchanged, `Writfold.Core.Packet.complete_implies_whole], total := some `Writfold.Core.Packet.complete_iff },
  { fn := `writfold_core.gate.answered, theorems := [`Writfold.Core.Gate.answered_loop_spec, `Writfold.Core.Gate.answered_spec, `Writfold.Core.Gate.answered_total], total := some `Writfold.Core.Gate.answered_total },
  { fn := `writfold_core.ground.cited, theorems := [`Writfold.Core.Ground.cited_spec, `Writfold.Core.Ground.absent_never_stands, `Writfold.Core.Ground.absent_never_moved, `Writfold.Core.Ground.present_unchanged, `Writfold.Core.Conform.cited_implements], total := some `Writfold.Core.Ground.cited_spec },
  { fn := `writfold_core.gate.outcome, theorems := [`Writfold.Core.Gate.outcome_fail_iff, `Writfold.Core.Gate.outcome_pass_iff, `Writfold.Core.Gate.outcome_spec, `Writfold.Core.Gate.empty_list_unchanged, `Writfold.Core.Gate.outcome_only_withholds, `Writfold.Core.Gate.listed_exit_unknown, `Writfold.Core.Gate.unlisted_exit_unchanged, `Writfold.Core.Gate.more_listed_refines, `Writfold.Core.Conform.gate_outcome_implements, `Writfold.Core.Conform.outcomeOf_settle], total := some `Writfold.Core.Gate.outcome_spec },
  { fn := `writfold_core.gate.standing, theorems := [`Writfold.Core.Gate.standing_met_iff, `Writfold.Core.Gate.standing_attested_iff, `Writfold.Core.Gate.standing_satisfied_iff, `Writfold.Core.Gate.standing_spec, `Writfold.Core.Gate.standing_waived_iff, `Writfold.Core.Conform.gate_standing_implements], total := some `Writfold.Core.Gate.standing_spec },
  { fn := `writfold_core.gate.stands, theorems := [`Writfold.Core.Gate.stands_spec], total := some `Writfold.Core.Gate.stands_spec },
]

private def calSpecs_6 : List ClaimSpec := [
  { fn := `writfold_core.gate.state, theorems := [`Writfold.Core.Gate.satisfied_only_by_current_pass, `Writfold.Core.Gate.state_ignores_unbound, `Writfold.Core.Gate.state_loop_spec, `Writfold.Core.Gate.state_other_subject, `Writfold.Core.Gate.state_satisfied_iff, `Writfold.Core.Gate.state_spec, `Writfold.Core.Gate.state_unbound_never_satisfies, `Writfold.Core.Conform.gate_state_implements], total := some `Writfold.Core.Gate.state_spec },
  { fn := `writfold_core.gate.statements, theorems := [`Writfold.Core.Gate.statements_loop_spec, `Writfold.Core.Gate.statements_spec], total := some `Writfold.Core.Gate.statements_spec },
  { fn := `writfold_core.ground.moved, theorems := [`Writfold.Core.Ground.moved_iff], total := some `Writfold.Core.Ground.moved_iff },
  { fn := `writfold_core.ground.of_gate, theorems := [`Writfold.Core.Ground.of_gate_attested_iff, `Writfold.Core.Ground.of_gate_grounded_iff, `Writfold.Core.Ground.of_gate_spec, `Writfold.Core.Ground.waiver_never_grounds, `Writfold.Core.Conform.ground_of_gate_implements], total := some `Writfold.Core.Ground.of_gate_spec },
  { fn := `writfold_core.ground.of_observation, theorems := [`Writfold.Core.Ground.of_observation_antitone, `Writfold.Core.Ground.of_observation_grounded_iff, `Writfold.Core.Conform.ground_of_observation_implements], total := some `Writfold.Core.Ground.of_observation_grounded_iff },
  { fn := `writfold_core.ground.of_receipt, theorems := [`Writfold.Core.Ground.of_receipt_grounded_iff, `Writfold.Core.Ground.of_receipt_never_attested, `Writfold.Core.Conform.ground_of_receipt_implements], total := some `Writfold.Core.Ground.of_receipt_grounded_iff },
  { fn := `writfold_core.ground.of_statement, theorems := [`Writfold.Core.Ground.of_statement_spec, `Writfold.Core.Conform.ground_of_statement_implements], total := some `Writfold.Core.Ground.of_statement_spec },
  { fn := `writfold_core.ground.of_token, theorems := [`Writfold.Core.Ground.of_token_grounded_iff, `Writfold.Core.Conform.ground_of_token_implements], total := some `Writfold.Core.Ground.of_token_grounded_iff },
  { fn := `writfold_core.guard.all_met, theorems := [`Writfold.Core.Guard.all_met_loop_spec, `Writfold.Core.Guard.all_met_spec, `Writfold.Core.Conform.guard_all_met_implements], total := some `Writfold.Core.Guard.all_met_spec },
  { fn := `writfold_core.guard.combine, theorems := [`Writfold.Core.Guard.combineOf_comm, `Writfold.Core.Guard.combineOf_assoc, `Writfold.Core.Guard.combineOf_pass_left, `Writfold.Core.Guard.combine_deny_iff, `Writfold.Core.Guard.combine_pass_iff, `Writfold.Core.Guard.combine_spec, `Writfold.Core.Conform.combine_implements], total := some `Writfold.Core.Guard.combine_spec },
  { fn := `writfold_core.guard.decide, theorems := [`Writfold.Core.Guard.decide_pass_iff, `Writfold.Core.Guard.decide_spec, `Writfold.Core.Guard.unknown_never_passes, `Writfold.Core.Conform.decide_implements, `Writfold.Core.Conform.guard_unknown_never_passes, `Writfold.Core.Guard.decide_never], total := some `Writfold.Core.Guard.decide_spec },
  { fn := `writfold_core.guard.call.with_left, theorems := [`Writfold.Core.Conform.with_left_implements], total := some `Writfold.Core.Conform.with_left_implements },
  { fn := `writfold_core.guard.mode_at, theorems := [`Writfold.Core.Conform.mode_at_implements, `Writfold.Core.Conform.mode_at_within, `Writfold.Core.Conform.effect_within_bound_passes, `Writfold.Core.Conform.stop_join_within_bound, `Writfold.Core.Conform.stop_spend_within_bound, `Writfold.Core.Conform.effect_after_bound_decides], total := some `Writfold.Core.Conform.mode_at_implements },
  { fn := `writfold_core.guard.effect, theorems := [`Writfold.Core.Guard.effect_audit_passes, `Writfold.Core.Guard.effect_enforce, `Writfold.Core.Guard.effect_spec, `Writfold.Core.Conform.guard_effect_implements, `Writfold.Core.Conform.after_never_refuses], total := some `Writfold.Core.Guard.effect_spec },
  { fn := `writfold_core.guard.gates_fact, theorems := [`Writfold.Core.Inventory.gates_unmet_when_incomplete, `Writfold.Core.Guard.gates_fact_met_iff, `Writfold.Core.Guard.gates_fact_never_unknown, `Writfold.Core.Conform.gates_fact_implements, `Writfold.Core.Conform.gates_fact_whole], total := some `Writfold.Core.Guard.gates_fact_met_iff },
  { fn := `writfold_core.guard.met, theorems := [`Writfold.Core.Guard.met_spec, `Writfold.Core.Conform.guard_met_implements], total := some `Writfold.Core.Guard.met_spec },
  { fn := `writfold_core.guard.nudge, theorems := [`Writfold.Core.Guard.nudge_spec, `Writfold.Core.Conform.nudge_implements], total := some `Writfold.Core.Guard.nudge_spec },
  { fn := `writfold_core.guard.nudge_with, theorems := [`Writfold.Core.Guard.nudge_with_iff, `Writfold.Core.Conform.nudge_with_implements], total := some `Writfold.Core.Guard.nudge_with_iff },
  { fn := `writfold_core.guard.verdict, theorems := [`Writfold.Core.Guard.verdict_spec, `Writfold.Core.Conform.guard_verdict_implements], total := some `Writfold.Core.Guard.verdict_spec },
  { fn := `writfold_core.guard.call.decide_all, theorems := [`Writfold.Core.Guard.ruled_spec, `Writfold.Core.Guard.decide_all_deny_iff, `Writfold.Core.Guard.decide_all_loop_spec, `Writfold.Core.Guard.decide_all_pass_iff, `Writfold.Core.Conform.guard_decide_all_implements, `Writfold.Core.Conform.guard_ruled_implements], total := some `Writfold.Core.Guard.decide_all_deny_iff },
  { fn := `writfold_core.guard.call.logged, theorems := [`Writfold.Core.Guard.logged_iff], total := some `Writfold.Core.Guard.logged_iff },
  { fn := `writfold_core.guard.require.gate_fact, theorems := [`Writfold.Core.Guard.gate_fact_met_iff, `Writfold.Core.Guard.gate_fact_unknown_iff, `Writfold.Core.Conform.gate_fact_implements], total := some `Writfold.Core.Guard.gate_fact_met_iff },
  { fn := `writfold_core.guard.require.gates_read, theorems := [`Writfold.Core.Guard.gates_read_met_iff, `Writfold.Core.Conform.gates_read_implements, `Writfold.Core.Conform.gates_read_unread, `Writfold.Core.Conform.gates_read_read], total := some `Writfold.Core.Guard.gates_read_met_iff },
  { fn := `writfold_core.guard.require.run_current, theorems := [`Writfold.Core.Guard.run_current_met_iff, `Writfold.Core.Conform.run_current_implements, `Writfold.Core.Conform.run_current_never_unknown], total := some `Writfold.Core.Guard.run_current_met_iff },
  { fn := `writfold_core.guard.require.step_fact, theorems := [`Writfold.Core.Guard.step_fact_met_iff, `Writfold.Core.Guard.step_fact_unknown_iff, `Writfold.Core.Conform.step_fact_implements], total := some `Writfold.Core.Guard.step_fact_met_iff },
  { fn := `writfold_core.idle.idle, theorems := [`Writfold.Core.Idle.idle_spec], total := some `Writfold.Core.Idle.idle_spec },
  { fn := `writfold_core.idle.newer, theorems := [`Writfold.Core.Idle.newer_past_end, `Writfold.Core.Idle.newer_spec, `Writfold.Core.Idle.newer_total], total := some `Writfold.Core.Idle.newer_total },
  { fn := `writfold_core.idle.newest, theorems := [`Writfold.Core.Idle.newest_loop_spec, `Writfold.Core.Idle.newest_spec], total := some `Writfold.Core.Idle.newest_spec },
  { fn := `writfold_core.idle.since, theorems := [`Writfold.Core.Idle.since_spec], total := some `Writfold.Core.Idle.since_spec },
  { fn := `writfold_core.investigation.Missing.none, theorems := [`Writfold.Core.Decision.none_spec], total := some `Writfold.Core.Decision.none_spec },
  { fn := `writfold_core.investigation.conclude, theorems := [`Writfold.Core.Conform.conclude_implements, `Writfold.Core.Decision.conclude_none_iff, `Writfold.Core.Decision.conclude_loop_spec, `Writfold.Core.Decision.conclude_spec], total := some `Writfold.Core.Decision.conclude_spec },
  { fn := `writfold_core.observe.embeds, theorems := [`Writfold.Core.Ground.embeds_iff], total := some `Writfold.Core.Ground.embeds_iff },
  { fn := `writfold_core.observe.grounds, theorems := [`Writfold.Core.Ground.grounds_iff], total := some `Writfold.Core.Ground.grounds_iff },
  { fn := `writfold_core.order.less, theorems := [`Writfold.Core.Order.less_loop_spec, `Writfold.Core.Order.less_spec], total := some `Writfold.Core.Order.less_spec },
  { fn := `writfold_core.order.newest, theorems := [`Writfold.Core.Order.newest_is_max, `Writfold.Core.Order.newest_loop_spec, `Writfold.Core.Order.newest_total], total := some `Writfold.Core.Order.newest_total },
  { fn := `writfold_core.order.precedes, theorems := [`Writfold.Core.Order.prec_irrefl, `Writfold.Core.Order.prec_trans, `Writfold.Core.Order.prec_total, `Writfold.Core.Order.precedes_spec], total := some `Writfold.Core.Order.precedes_spec },
  { fn := `writfold_core.pin.current_under, theorems := [`Writfold.Core.Pin.current_under_about, `Writfold.Core.Pin.current_under_refines, `Writfold.Core.Pin.current_under_spec, `Writfold.Core.Conform.pin_current_under_implements], total := some `Writfold.Core.Pin.current_under_spec },
  { fn := `writfold_core.pin.holds_from, theorems := [`Writfold.Core.Pin.holds_from_loop_spec, `Writfold.Core.Pin.holds_from_total], total := some `Writfold.Core.Pin.holds_from_total },
  { fn := `writfold_core.pin.nothing_found, theorems := [`Writfold.Core.Pin.nothing_found_refines, `Writfold.Core.Pin.nothing_found_spec, `Writfold.Core.Conform.pin_nothing_found_implements], total := some `Writfold.Core.Pin.nothing_found_spec },
  { fn := `writfold_core.pin.timed, theorems := [`Writfold.Core.Pin.timed_untimed, `Writfold.Core.Pin.timed_aged_iff, `Writfold.Core.Pin.timed_never_moved, `Writfold.Core.Pin.timed_spec], total := some `Writfold.Core.Pin.timed_spec },
]

private def calSpecs_7 : List ClaimSpec := [
  { fn := `writfold_core.receipt.of_receipt, theorems := [`Writfold.Core.Ground.ground_receipt_exact, `Writfold.Core.Ground.another_pass_cannot_renew, `Writfold.Core.Conform.cited_pass_implements], total := some `Writfold.Core.Ground.ground_receipt_exact },
  { fn := `writfold_core.receipt.receipt_time, theorems := [`Writfold.Core.Pin.time_pin_exact, `Writfold.Core.Pin.time_missing_never_holds, `Writfold.Core.Pin.no_age_identity, `Writfold.Core.Conform.receipt_time_implements], total := some `Writfold.Core.Pin.time_pin_exact },
  { fn := `writfold_core.receipt.eligible, theorems := [`Writfold.Core.GatePremise.eligible_spec, `Writfold.Core.GatePremise.eligible_total, `Writfold.Core.Conform.eligible_implements], total := some `Writfold.Core.GatePremise.eligible_total },
  { fn := `writfold_core.pin.revision, theorems := [`Writfold.Core.Premise.revision_empty_never_holds, `Writfold.Core.Premise.revision_held_iff, `Writfold.Core.Premise.revision_moved_resolved, `Writfold.Core.Premise.revision_never_aged, `Writfold.Core.Premise.revision_spec, `Writfold.Core.Premise.revision_total, `Writfold.Core.Premise.revision_unresolved, `Writfold.Core.Conform.pin_revision_implements], total := some `Writfold.Core.Premise.revision_total },
  { fn := `writfold_core.revision.cited, theorems := [`Writfold.Core.Conform.revision_cited_implements, `Writfold.Core.Conform.cited_unread_unknown, `Writfold.Core.Revision.cited_changed_told, `Writfold.Core.Revision.cited_fresh_needs_held, `Writfold.Core.Revision.cited_held_refines, `Writfold.Core.Revision.cited_spec, `Writfold.Core.Revision.cited_total, `Writfold.Core.Revision.cited_unresolved], total := some `Writfold.Core.Revision.cited_total },
  { fn := `writfold_core.revision.current, theorems := [`Writfold.Core.Conform.current_implements, `Writfold.Core.Conform.current_keeps_state, `Writfold.Core.Revision.current_met_iff, `Writfold.Core.Revision.current_spec], total := some `Writfold.Core.Revision.current_spec },
  { fn := `writfold_core.revision.old, theorems := [`Writfold.Core.Conform.old_implements, `Writfold.Core.Revision.old_here_iff, `Writfold.Core.Revision.old_spec, `Writfold.Core.Revision.old_total, `Writfold.Core.Revision.old_unresolved], total := some `Writfold.Core.Revision.old_total },
  { fn := `writfold_core.revision.hop, theorems := [`Writfold.Core.Conform.hop_implements, `Writfold.Core.Revision.hop_judged_iff, `Writfold.Core.Revision.hop_spec], total := some `Writfold.Core.Revision.hop_spec },
  { fn := `writfold_core.revision.successor, theorems := [`Writfold.Core.Conform.successor_gap_never_told, `Writfold.Core.Conform.successor_implements, `Writfold.Core.Conform.superseded_never_itself, `Writfold.Core.Revision.replaced_never_itself, `Writfold.Core.Revision.successor_gap_unknown, `Writfold.Core.Revision.successor_itself_iff, `Writfold.Core.Revision.successor_spec, `Writfold.Core.Revision.successor_told_iff, `Writfold.Core.Revision.successor_total], total := some `Writfold.Core.Revision.successor_total },
  { fn := `writfold_core.plan.advance, theorems := [`Writfold.Core.Plan.advance_facts_ok_iff, `Writfold.Core.Plan.advance_facts_spec, `Writfold.Core.Plan.advance_undefined_refused, `Writfold.Core.Plan.done_only_when_met, `Writfold.Core.Conform.plan_advance_implements, `Writfold.Core.Conform.plan_advance_undefined_never_passes, `Writfold.Core.Conform.done_only_when_met], total := some `Writfold.Core.Plan.advance_facts_spec },
  { fn := `writfold_core.plan.advance_check, theorems := [`Writfold.Core.Plan.advance_check_spec, `Writfold.Core.Plan.advance_ok_iff, `Writfold.Core.Conform.plan_advance_check_implements], total := some `Writfold.Core.Plan.advance_check_spec },
  { fn := `writfold_core.plan.close_check, theorems := [`Writfold.Core.Plan.close_check_spec], total := some `Writfold.Core.Plan.close_check_spec },
  { fn := `writfold_core.plan.closed, theorems := [`Writfold.Core.Conform.plan_closed_implements, `Writfold.Core.Plan.closed_spec], total := some `Writfold.Core.Plan.closed_spec },
  { fn := `writfold_core.plan.contains, theorems := [`Writfold.Core.Plan.contains_loop_spec, `Writfold.Core.Plan.contains_spec], total := some `Writfold.Core.Plan.contains_spec },
  { fn := `writfold_core.plan.current, theorems := [`Writfold.Core.Conform.plan_current_implements, `Writfold.Core.Plan.current_least, `Writfold.Core.Plan.current_loop_spec, `Writfold.Core.Plan.current_spec, `Writfold.Core.Plan.locked_stays_current], total := some `Writfold.Core.Plan.current_spec },
  { fn := `writfold_core.plan.fact_met, theorems := [`Writfold.Core.Plan.fact_met_spec, `Writfold.Core.Conform.plan_fact_met_implements], total := some `Writfold.Core.Plan.fact_met_spec },
  { fn := `writfold_core.plan.first_owed, theorems := [`Writfold.Core.Plan.first_owed_loop_spec, `Writfold.Core.Plan.first_owed_spec, `Writfold.Core.Conform.plan_first_owed_implements], total := some `Writfold.Core.Plan.first_owed_spec },
  { fn := `writfold_core.plan.met_all, theorems := [`Writfold.Core.Plan.met_all_loop_spec, `Writfold.Core.Plan.met_all_spec, `Writfold.Core.Conform.plan_met_all_implements], total := some `Writfold.Core.Plan.met_all_spec },
  { fn := `writfold_core.plan.skip_check, theorems := [`Writfold.Core.Plan.skip_check_spec, `Writfold.Core.Plan.skip_ok_iff, `Writfold.Core.Conform.plan_skip_check_implements], total := some `Writfold.Core.Plan.skip_check_spec },
  { fn := `writfold_core.plan.skipped, theorems := [`Writfold.Core.Plan.locked_skip_never_closes, `Writfold.Core.Plan.skipped_spec], total := some `Writfold.Core.Plan.skipped_spec },
  { fn := `writfold_core.plan.splice, theorems := [`Writfold.Core.Plan.splice_keeps_existing, `Writfold.Core.Plan.splice_keeps_prefix, `Writfold.Core.Plan.splice_new_open, `Writfold.Core.Plan.splice_current, `Writfold.Core.Plan.splice_loop0_spec, `Writfold.Core.Plan.splice_loop1_spec, `Writfold.Core.Plan.splice_loop2_spec, `Writfold.Core.Plan.splice_spec, `Writfold.Core.Plan.splice_clamped_spec, `Writfold.Core.Plan.splice_total], total := some `Writfold.Core.Plan.splice_total },
  { fn := `writfold_core.plan.splice_check, theorems := [`Writfold.Core.Plan.splice_admitted, `Writfold.Core.Plan.splice_check_already_iff, `Writfold.Core.Plan.splice_check_depth, `Writfold.Core.Plan.splice_check_spec, `Writfold.Core.Plan.splice_idempotent], total := some `Writfold.Core.Plan.splice_check_spec },
  { fn := `writfold_core.plan.stale, theorems := [`Writfold.Core.Conform.plan_stale_implements, `Writfold.Core.Plan.stale_never_current, `Writfold.Core.Plan.stale_spec], total := some `Writfold.Core.Plan.stale_spec },
  { fn := `writfold_core.plan.recheck.still_stands, theorems := [`Writfold.Core.Recheck.stands_iff, `Writfold.Core.Recheck.still_stands_spec], total := some `Writfold.Core.Recheck.still_stands_spec },
  { fn := `writfold_core.plan.recheck.writable, theorems := [`Writfold.Core.Recheck.closed_refuses, `Writfold.Core.Recheck.sidecar_wins, `Writfold.Core.Recheck.writable_spec], total := some `Writfold.Core.Recheck.writable_spec },
  { fn := `writfold_core.pointer.is_set, theorems := [`Writfold.Core.Pointer.ended_not_skipped, `Writfold.Core.Pointer.is_set_spec, `Writfold.Core.Pointer.level_spec, `Writfold.Core.Pointer.open_spec, `Writfold.Core.Pointer.session_decides, `Writfold.Core.Pointer.tree_decides], total := some `Writfold.Core.Pointer.is_set_spec },
  { fn := `writfold_core.pointer.level, theorems := [`Writfold.Core.Pointer.ended_not_skipped, `Writfold.Core.Pointer.level_spec, `Writfold.Core.Pointer.open_spec, `Writfold.Core.Pointer.session_decides, `Writfold.Core.Conform.level_implements], total := some `Writfold.Core.Pointer.level_spec },
  { fn := `writfold_core.pointer.open, theorems := [`Writfold.Core.Pointer.other_session_undisturbed, `Writfold.Core.Pointer.ended_not_skipped, `Writfold.Core.Pointer.open_spec, `Writfold.Core.Pointer.session_decides, `Writfold.Core.Pointer.shared_alone, `Writfold.Core.Conform.open_implements], total := some `Writfold.Core.Pointer.open_spec },
  { fn := `writfold_core.pointer.writes, theorems := [`Writfold.Core.Pointer.writer_reads_its_run, `Writfold.Core.Pointer.writes_spec], total := some `Writfold.Core.Pointer.writes_spec },
  { fn := `writfold_core.policy.all_passed, theorems := [`Writfold.Core.Conform.all_passed_implements, `Writfold.Core.Policy.all_passed_loop_spec, `Writfold.Core.Policy.all_passed_spec], total := some `Writfold.Core.Policy.all_passed_spec },
  { fn := `writfold_core.policy.any_attested, theorems := [`Writfold.Core.Policy.any_attested_loop_spec, `Writfold.Core.Policy.any_attested_spec], total := some `Writfold.Core.Policy.any_attested_spec },
  { fn := `writfold_core.policy.any_moved, theorems := [`Writfold.Core.Policy.any_moved_loop_spec, `Writfold.Core.Policy.any_moved_spec], total := some `Writfold.Core.Policy.any_moved_spec },
  { fn := `writfold_core.policy.any_open, theorems := [`Writfold.Core.Policy.any_open_loop_spec, `Writfold.Core.Policy.any_open_spec], total := some `Writfold.Core.Policy.any_open_spec },
  { fn := `writfold_core.policy.any_unpinned, theorems := [`Writfold.Core.Policy.any_unpinned_loop_spec, `Writfold.Core.Policy.any_unpinned_spec], total := some `Writfold.Core.Policy.any_unpinned_spec },
  { fn := `writfold_core.policy.any_waived, theorems := [`Writfold.Core.Policy.any_waived_loop_spec, `Writfold.Core.Policy.any_waived_spec], total := some `Writfold.Core.Policy.any_waived_spec },
  { fn := `writfold_core.policy.close, theorems := [`Writfold.Core.Conform.policy_close_implements, `Writfold.Core.Conform.closeState_onto, `Writfold.Core.Policy.close_open_iff, `Writfold.Core.Policy.close_passed_iff, `Writfold.Core.Policy.close_spec, `Writfold.Core.Policy.close_waived_iff], total := some `Writfold.Core.Policy.close_spec },
  { fn := `writfold_core.policy.met, theorems := [`Writfold.Core.Policy.waiver_rejected_never_met, `Writfold.Core.Policy.met_narrows, `Writfold.Core.Policy.met_default, `Writfold.Core.Policy.met_spec, `Writfold.Core.Conform.policy_met_implements, `Writfold.Core.Conform.narrow_met_iff], total := some `Writfold.Core.Policy.met_spec },
  { fn := `writfold_core.policy.pin_all, theorems := [`Writfold.Core.Policy.pin_all_moved_iff, `Writfold.Core.Policy.pin_all_same_iff, `Writfold.Core.Policy.pin_all_spec], total := some `Writfold.Core.Policy.pin_all_spec },
  { fn := `writfold_core.policy.pin_one, theorems := [`Writfold.Core.Policy.pin_one_same_iff, `Writfold.Core.Policy.pin_one_spec, `Writfold.Core.Policy.pin_one_unpinned_iff, `Writfold.Core.Policy.pinned_change_is_moved], total := some `Writfold.Core.Policy.pin_one_spec },
  { fn := `writfold_core.policy.summary, theorems := [`Writfold.Core.Policy.lines_agree_with_summary, `Writfold.Core.Policy.empty_never_complete, `Writfold.Core.Policy.exception_never_clean, `Writfold.Core.Policy.moved_never_complete, `Writfold.Core.Policy.open_never_complete, `Writfold.Core.Policy.summary_complete_iff, `Writfold.Core.Policy.summary_spec, `Writfold.Core.Conform.policy_summary_implements], total := some `Writfold.Core.Policy.summary_spec },
]

private def calSpecs_8 : List ClaimSpec := [
  { fn := `writfold_core.policy.lines.all_skipped, theorems := [`Writfold.Core.Policy.is_skipped_spec, `Writfold.Core.Policy.all_skipped_loop_spec, `Writfold.Core.Policy.all_skipped_spec], total := some `Writfold.Core.Policy.all_skipped_spec },
  { fn := `writfold_core.policy.lines.closes, theorems := [`Writfold.Core.Policy.closes_spec], total := some `Writfold.Core.Policy.closes_spec },
  { fn := `writfold_core.policy.lines.lines_clean, theorems := [`Writfold.Core.Policy.lines_clean_iff, `Writfold.Core.Policy.lines_flagged_never_clean, `Writfold.Core.Conform.lines_clean_implements], total := some `Writfold.Core.Policy.lines_clean_iff },
  { fn := `writfold_core.policy.lines.owed_met, theorems := [`Writfold.Core.Policy.owed_met_loop_spec, `Writfold.Core.Policy.owed_met_spec, `Writfold.Core.Conform.owed_met_implements], total := some `Writfold.Core.Policy.owed_met_spec },
  { fn := `writfold_core.policy.repin.in_force, theorems := [`Writfold.Core.Policy.in_force_loop_spec, `Writfold.Core.Policy.in_force_none_iff, `Writfold.Core.Policy.in_force_spec], total := some `Writfold.Core.Policy.in_force_spec },
  { fn := `writfold_core.policy.repin.repin_check, theorems := [`Writfold.Core.Policy.repin_check_spec, `Writfold.Core.Policy.repin_closed_refused, `Writfold.Core.Policy.repin_keeps_skips, `Writfold.Core.Policy.repin_ok_iff, `Writfold.Core.Policy.repin_unmoved_refused, `Writfold.Core.Conform.repin_check_implements], total := some `Writfold.Core.Policy.repin_check_spec },
  { fn := `writfold_core.scope.char_step, theorems := [`Writfold.Core.Scope.char_step_outside, `Writfold.Core.Scope.char_step_spec, `Writfold.Core.Scope.char_step_total], total := some `Writfold.Core.Scope.char_step_total },
  { fn := `writfold_core.scope.covers, theorems := [`Writfold.Core.Scope.covers_iff, `Writfold.Core.Scope.covers_loop_spec, `Writfold.Core.Scope.exclusion_wins, `Writfold.Core.Scope.no_pattern_no_scope, `Writfold.Core.Scope.repos_agree_with_covers], total := some `Writfold.Core.Scope.covers_iff },
  { fn := `writfold_core.scope.globstar, theorems := [`Writfold.Core.Scope.globstar_spec], total := some `Writfold.Core.Scope.globstar_spec },
  { fn := `writfold_core.scope.include, theorems := [`Writfold.Core.Scope.segment_iff, `Writfold.Core.Scope.segments_iff, `Writfold.Core.Scope.include_spec], total := some `Writfold.Core.Scope.include_spec },
  { fn := `writfold_core.scope.path_step, theorems := [`Writfold.Core.Scope.path_step_outside, `Writfold.Core.Scope.path_step_spec, `Writfold.Core.Scope.path_step_total], total := some `Writfold.Core.Scope.path_step_total },
  { fn := `writfold_core.scope.same_char, theorems := [`Writfold.Core.Scope.same_char_spec], total := some `Writfold.Core.Scope.same_char_spec },
  { fn := `writfold_core.store.artifact, theorems := [`Writfold.Core.Store.artifact_admit_iff, `Writfold.Core.Store.artifact_admit_reads_fresh, `Writfold.Core.Store.artifact_no_blob, `Writfold.Core.Store.artifact_no_commit, `Writfold.Core.Store.artifact_not_found, `Writfold.Core.Store.artifact_short_rev, `Writfold.Core.Store.artifact_unanchored, `Writfold.Core.Store.artifact_undeclared, `Writfold.Core.Conform.store_artifact_implements], total := some `Writfold.Core.Store.artifact_admit_iff },
  { fn := `writfold_core.store.basis, theorems := [`Writfold.Core.Store.basis_head_default, `Writfold.Core.Store.basis_pin_iff], total := some `Writfold.Core.Store.basis_pin_iff },
  { fn := `writfold_core.store.claim, theorems := [`Writfold.Core.Store.claim_ambiguous_iff, `Writfold.Core.Store.claim_exact_wins, `Writfold.Core.Store.claim_listed_iff, `Writfold.Core.Store.claim_needs_store, `Writfold.Core.Store.claim_unknown_iff, `Writfold.Core.Conform.claim_implements], total := some `Writfold.Core.Store.claim_ambiguous_iff },
  { fn := `writfold_core.store.pin_recordable, theorems := [`Writfold.Core.Store.code_recorded_unverifiable_never, `Writfold.Core.Conform.store_pin_recordable_implements], total := some `Writfold.Core.Store.code_recorded_unverifiable_never },
  { fn := `writfold_core.store.pinned, theorems := [`Writfold.Core.Store.pinned_behind_unverifiable, `Writfold.Core.Store.pinned_fresh_iff, `Writfold.Core.Store.pinned_other_bytes, `Writfold.Core.Store.pinned_unanchored_gone, `Writfold.Core.Conform.store_pinned_implements], total := some `Writfold.Core.Store.pinned_fresh_iff },
  { fn := `writfold_core.store.recorded, theorems := [`Writfold.Core.Store.code_head_never_recorded, `Writfold.Core.Store.code_recorded_iff], total := some `Writfold.Core.Store.code_recorded_iff },
  { fn := `writfold_core.store.resolve, theorems := [`Writfold.Core.Store.resolve_committed_needs_origin, `Writfold.Core.Store.resolve_flag_only_map, `Writfold.Core.Store.resolve_map_wins, `Writfold.Core.Store.resolve_mismatch_iff, `Writfold.Core.Store.resolve_missing_iff, `Writfold.Core.Store.resolve_search_before_hint, `Writfold.Core.Conform.store_resolve_implements], total := some `Writfold.Core.Store.resolve_committed_needs_origin },
  { fn := `writfold_core.store.snapshot, theorems := [`Writfold.Core.Store.snapshot_order, `Writfold.Core.Store.snapshot_record_iff, `Writfold.Core.Store.snapshot_record_is_fresh, `Writfold.Core.Store.snapshot_stage_iff, `Writfold.Core.Store.snapshot_uncommitted_withheld, `Writfold.Core.Conform.store_snapshot_implements], total := some `Writfold.Core.Store.snapshot_order },
  { fn := `writfold_core.store.use_recorded, theorems := [`Writfold.Core.Store.code_local_wins, `Writfold.Core.Store.use_recorded_iff, `Writfold.Core.Conform.store_use_recorded_implements], total := some `Writfold.Core.Store.use_recorded_iff },
  { fn := `writfold_core.subject.pick, theorems := [`Writfold.Core.Subject.here_outside_kb_wins, `Writfold.Core.Subject.kb_only_for_checkout, `Writfold.Core.Subject.pick_spec, `Writfold.Core.Subject.recorded_never_kb_checkout, `Writfold.Core.Subject.some_subject, `Writfold.Core.Subject.unchanged_unless_checkout, `Writfold.Core.Conform.pick_implements], total := some `Writfold.Core.Subject.pick_spec },
  { fn := `writfold_core.home.home, theorems := [`Writfold.Core.Home.ambiguous_never_kb, `Writfold.Core.Home.directory_wins, `Writfold.Core.Home.home_spec, `Writfold.Core.Home.kb_only_without_candidates, `Writfold.Core.Home.outside_unchanged, `Writfold.Core.Conform.home_implements], total := some `Writfold.Core.Home.home_spec },
  { fn := `writfold_core.brief.listed, theorems := [`Writfold.Core.Brief.listed_bounded, `Writfold.Core.Brief.listed_spec], total := some `Writfold.Core.Brief.listed_spec },
  { fn := `writfold_core.brief.left, theorems := [`Writfold.Core.Brief.accounted, `Writfold.Core.Brief.left_spec, `Writfold.Core.Brief.left_zero_iff, `Writfold.Core.Brief.listed_newest, `Writfold.Core.Conform.brief_left_counted, `Writfold.Core.Conform.brief_left_implements], total := some `Writfold.Core.Brief.left_spec },
  { fn := `writfold_core.miss.found, theorems := [`Writfold.Core.Miss.found_loop_spec, `Writfold.Core.Miss.found_spec], total := some `Writfold.Core.Miss.found_spec },
  { fn := `writfold_core.miss.propose, theorems := [`Writfold.Core.Conform.propose_implements, `Writfold.Core.Conform.propose_named_never, `Writfold.Core.Miss.no_proposal_when_phrase_names_another, `Writfold.Core.Miss.offer_iff, `Writfold.Core.Miss.proposal_only_after_miss], total := some `Writfold.Core.Miss.offer_iff },
  { fn := `writfold_core.miss.accept, theorems := [`Writfold.Core.Miss.apply_iff, `Writfold.Core.Miss.retry_iff], total := some `Writfold.Core.Miss.apply_iff },
  { fn := `writfold_core.verdict.aged, theorems := [`Writfold.Core.Verdict.aged_expired_iff, `Writfold.Core.Verdict.aged_spec], total := some `Writfold.Core.Verdict.aged_spec },
  { fn := `writfold_core.verdict.exchange, theorems := [`Writfold.Core.Verdict.exchange_said_iff, `Writfold.Core.Verdict.exchange_spec], total := some `Writfold.Core.Verdict.exchange_spec },
  { fn := `writfold_core.verdict.expired, theorems := [`Writfold.Core.Verdict.expired_spec], total := some `Writfold.Core.Verdict.expired_spec },
  { fn := `writfold_core.verdict.handshake, theorems := [`Writfold.Core.Verdict.handshake_spec], total := some `Writfold.Core.Verdict.handshake_spec },
  { fn := `writfold_core.verdict.lifetime, theorems := [`Writfold.Core.Verdict.lifetime_spec], total := some `Writfold.Core.Verdict.lifetime_spec },
  { fn := `writfold_core.verdict.observed, theorems := [`Writfold.Core.Verdict.absence_never_evidence, `Writfold.Core.Verdict.changed_gate_never_fresh, `Writfold.Core.Verdict.changed_witness, `Writfold.Core.Verdict.checker_fresh_iff, `Writfold.Core.Verdict.gone_witness, `Writfold.Core.Verdict.history_only_refines, `Writfold.Core.Verdict.moved_span_never_fresh, `Writfold.Core.Verdict.observed_fresh_iff, `Writfold.Core.Verdict.observed_spec, `Writfold.Core.Verdict.rename_never_fresh, `Writfold.Core.Verdict.unknown_blob_changed_only_by_span, `Writfold.Core.Verdict.unsearched_never_fresh, `Writfold.Core.Verdict.observed_monotone, `Writfold.Core.Verdict.observedOf_mono, `Writfold.Core.Verdict.observed_below, `Writfold.Core.Verdict.observed_undecided, `Writfold.Core.Conform.verdictTri_refines], total := some `Writfold.Core.Verdict.observed_spec },
  { fn := `writfold_core.verdict.declared, theorems := [`Writfold.Core.Verdict.declared_spec, `Writfold.Core.Verdict.declared_gone_needs_whole, `Writfold.Core.Verdict.declared_ambiguous_unverifiable, `Writfold.Core.Verdict.declared_changed_names_one, `Writfold.Core.Verdict.declared_renamed_needs_whole, `Writfold.Core.Conform.declared_implements], total := some `Writfold.Core.Verdict.declared_spec },
  { fn := `writfold_core.verdict.other_blob, theorems := [`Writfold.Core.Verdict.other_blob_spec, `Writfold.Core.Verdict.unfetched_never_decides, `Writfold.Core.Verdict.fetch_only_refines, `Writfold.Core.Conform.verdict_other_blob_implements], total := some `Writfold.Core.Verdict.other_blob_spec },
  { fn := `writfold_core.verdict.missing, theorems := [`Writfold.Core.Verdict.missing_spec, `Writfold.Core.Verdict.identity_needs_no_bytes, `Writfold.Core.Conform.verdict_missing_implements], total := some `Writfold.Core.Verdict.missing_spec },
  { fn := `writfold_core.verdict.with_mark, theorems := [`Writfold.Core.Verdict.mark_keeps_change, `Writfold.Core.Verdict.mark_never_fresh, `Writfold.Core.Verdict.with_mark_spec, `Writfold.Core.Conform.verdict_with_mark_implements], total := some `Writfold.Core.Verdict.with_mark_spec },
  { fn := `writfold_core.verdict.locate.place, theorems := [`Writfold.Core.Verdict.place_absent_iff, `Writfold.Core.Verdict.place_at_iff, `Writfold.Core.Verdict.place_loop_spec, `Writfold.Core.Verdict.place_same_iff], total := some `Writfold.Core.Verdict.place_absent_iff },
  { fn := `writfold_core.verdict.locate.window, theorems := [`Writfold.Core.Verdict.window_spec], total := some `Writfold.Core.Verdict.window_spec },
]

private def calSpecs_9 : List ClaimSpec := [
  { fn := `writfold_core.verdict.recorded.before, theorems := [`Writfold.Core.Recorded.before_spec], total := some `Writfold.Core.Recorded.before_spec },
  { fn := `writfold_core.verdict.recorded.best_recorded, theorems := [`Writfold.Core.Recorded.best_recorded_loop_spec, `Writfold.Core.Recorded.best_recorded_spec], total := some `Writfold.Core.Recorded.best_recorded_spec },
  { fn := `writfold_core.verdict.recorded.better, theorems := [`Writfold.Core.Recorded.better_past_end, `Writfold.Core.Recorded.better_spec, `Writfold.Core.Recorded.better_total], total := some `Writfold.Core.Recorded.better_total },
  { fn := `writfold_core.verdict.recorded.newest, theorems := [`Writfold.Core.Recorded.newest_never_unverifiable, `Writfold.Core.Recorded.newest_spec], total := some `Writfold.Core.Recorded.newest_spec },
  { fn := `writfold_core.verdict.recorded.recordable, theorems := [`Writfold.Core.Recorded.recordable_iff, `Writfold.Core.Conform.recorded_recordable_implements], total := some `Writfold.Core.Recorded.recordable_iff },
  { fn := `writfold_core.verdict.recorded.recorded_age, theorems := [`Writfold.Core.Recorded.recorded_age_spec], total := some `Writfold.Core.Recorded.recorded_age_spec },
  { fn := `writfold_core.walk.complete, theorems := [`Writfold.Core.Walk.complete_iff, `Writfold.Core.Conform.walk_complete_implements], total := some `Writfold.Core.Walk.complete_iff },
  { fn := `writfold_core.inventory.complete, theorems := [`Writfold.Core.Inventory.complete_loop_spec, `Writfold.Core.Inventory.complete_spec, `Writfold.Core.Inventory.complete_total, `Writfold.Core.Conform.inventory_complete_implements], total := some `Writfold.Core.Inventory.complete_total },
  { fn := `writfold_core.inventory.unreadable, theorems := [`Writfold.Core.Inventory.unreadable_loop_spec, `Writfold.Core.Inventory.unreadable_pos_iff, `Writfold.Core.Inventory.unreadable_total, `Writfold.Core.Conform.unreadable_implements], total := some `Writfold.Core.Inventory.unreadable_total },
  { fn := `writfold_core.inventory.all_true, theorems := [`Writfold.Core.Inventory.all_true_loop_spec, `Writfold.Core.Inventory.all_true_spec, `Writfold.Core.Inventory.all_true_total, `Writfold.Core.Conform.all_true_implements], total := some `Writfold.Core.Inventory.all_true_total },
  { fn := `writfold_core.handoff.first_failing, theorems := [`Writfold.Core.Handoff.first_failing_loop_spec, `Writfold.Core.Handoff.first_failing_spec, `Writfold.Core.Handoff.first_failing_total], total := some `Writfold.Core.Handoff.first_failing_total },
  { fn := `writfold_core.graph.any, theorems := [`Writfold.Core.Graph.any_loop_spec, `Writfold.Core.Graph.any_spec, `Writfold.Core.Graph.any_total], total := some `Writfold.Core.Graph.any_total },
  { fn := `writfold_core.plan.round.superseded_any, theorems := [`Writfold.Core.Round.superseded_any_loop_spec, `Writfold.Core.Round.superseded_any_iff, `Writfold.Core.Round.superseded_any_total], total := some `Writfold.Core.Round.superseded_any_total },
  { fn := `writfold_core.plan.round.judged_at, theorems := [`Writfold.Core.Round.judged_at_spec, `Writfold.Core.Round.judged_at_total], total := some `Writfold.Core.Round.judged_at_total },
  { fn := `writfold_core.plan.round.owed_or, theorems := [`Writfold.Core.Round.owed_or_spec], total := none },
  { fn := `writfold_core.plan.round.again_check, theorems := [`Writfold.Core.Round.again_admitted_iff, `Writfold.Core.Round.again_bounded, `Writfold.Core.Round.spent_never_again, `Writfold.Core.Round.again_spec, `Writfold.Core.Round.again_total, `Writfold.Core.Conform.round_again_check_implements], total := some `Writfold.Core.Round.again_total },
  { fn := `writfold_core.plan.round.advance_check, theorems := [`Writfold.Core.Round.advance_implies_plan_advance, `Writfold.Core.Round.spent_never_advances, `Writfold.Core.Round.advance_iff, `Writfold.Core.Round.advance_total, `Writfold.Core.Conform.round_advance_check_implements], total := some `Writfold.Core.Round.advance_total },
  { fn := `writfold_core.catalog.any_conflict, theorems := [`Writfold.Core.Catalog.conflicts_spec, `Writfold.Core.Catalog.any_conflict_loop_spec, `Writfold.Core.Catalog.any_conflict_spec, `Writfold.Core.Catalog.any_conflict_total], total := some `Writfold.Core.Catalog.any_conflict_total },
  { fn := `writfold_core.catalog.any_change, theorems := [`Writfold.Core.Catalog.changes_spec, `Writfold.Core.Catalog.any_change_loop_spec, `Writfold.Core.Catalog.any_change_spec, `Writfold.Core.Catalog.any_change_total], total := some `Writfold.Core.Catalog.any_change_total },
  { fn := `writfold_core.runs.shown, theorems := [`Writfold.Core.Runs.hidden_iff, `Writfold.Core.Runs.all_listed, `Writfold.Core.Runs.flagged_iff, `Writfold.Core.Runs.shown_spec], total := some `Writfold.Core.Runs.shown_spec },
  { fn := `writfold_core.runs.complete, theorems := [`Writfold.Core.Runs.no_manifest_incomplete, `Writfold.Core.Runs.unreadable_incomplete, `Writfold.Core.Runs.complete_spec, `Writfold.Core.Conform.runs_complete_implements, `Writfold.Core.Conform.runs_no_manifest_incomplete, `Writfold.Core.Conform.runs_unreadable_incomplete], total := some `Writfold.Core.Runs.complete_spec },
  { fn := `writfold_core.runs.keyed, theorems := [`Writfold.Core.Runs.keyed_spec, `Writfold.Core.Runs.keyed_new_iff_none, `Writfold.Core.Runs.ambiguous_never_chooses, `Writfold.Core.Conform.keyed_implements], total := some `Writfold.Core.Runs.keyed_spec },
  { fn := `writfold_core.passage.pass, theorems := [`Writfold.Core.Passage.all_met_all, `Writfold.Core.Passage.pass_spec, `Writfold.Core.Passage.no_policy_unchanged, `Writfold.Core.Passage.clean_needs_met, `Writfold.Core.Passage.unknown_never_clean, `Writfold.Core.Passage.past_needs_reason, `Writfold.Core.Passage.past_never_clean, `Writfold.Core.Conform.pass_implements, `Writfold.Core.Conform.passageOf_onto], total := some `Writfold.Core.Passage.pass_spec },
  { fn := `writfold_core.vale.weigh, theorems := [`Writfold.Core.Vale.weigh_spec, `Writfold.Core.Vale.weigh_never, `Writfold.Core.Vale.weigh_error_blocks, `Writfold.Core.Vale.weigh_mono], total := some `Writfold.Core.Vale.weigh_spec },
  { fn := `writfold_core.vale.usable, theorems := [`Writfold.Core.Vale.usable_spec, `Writfold.Core.Vale.usable_exit_agrees, `Writfold.Core.Vale.usable_exit], total := some `Writfold.Core.Vale.usable_spec },
  { fn := `writfold_core.vale.rules, theorems := [`Writfold.Core.Vale.rules_spec], total := some `Writfold.Core.Vale.rules_spec },
  { fn := `writfold_core.vale.settle, theorems := [`Writfold.Core.Vale.settle_spec, `Writfold.Core.Vale.settle_unusable_unknown, `Writfold.Core.Vale.settle_no_coverage_unknown, `Writfold.Core.Vale.settle_pass_iff, `Writfold.Core.Vale.settle_fail_iff, `Writfold.Core.Vale.settle_advice_never_decides, `Writfold.Core.Vale.settle_perm, `Writfold.Core.Vale.settle_agrees, `Writfold.Core.Vale.countB_weigh_zero, `Writfold.Core.Vale.pass_stricter_pass, `Writfold.Core.Conform.vale_settle_implements], total := some `Writfold.Core.Vale.settle_spec },
  { fn := `writfold_core.compose.covers, theorems := [`Writfold.Core.Compose.covers_loop_spec, `Writfold.Core.Compose.covers_spec, `Writfold.Core.Compose.covers_none_iff, `Writfold.Core.Conform.compose_covers_implements], total := some `Writfold.Core.Compose.covers_spec },
  { fn := `writfold_core.compose.closure, theorems := [`Writfold.Core.Compose.closure_loop_spec, `Writfold.Core.Compose.closure_spec, `Writfold.Core.Compose.closure_ok_iff, `Writfold.Core.Compose.more_skills_never_admit, `Writfold.Core.Conform.compose_closure_implements], total := some `Writfold.Core.Compose.closure_spec },
  { fn := `writfold_core.invoke.prepare_check, theorems := [`Writfold.Core.Invoke.prepare_check_spec, `Writfold.Core.Invoke.firstRefusal_none_iff, `Writfold.Core.Invoke.prepare_ok_iff, `Writfold.Core.Invoke.plan_missing_refused, `Writfold.Core.Invoke.packet_incomplete_refused, `Writfold.Core.Invoke.out_inside_refused, `Writfold.Core.Invoke.for_unknown_refused, `Writfold.Core.Conform.prepare_check_implements], total := some `Writfold.Core.Invoke.prepare_check_spec },
  { fn := `writfold_core.invoke.bound, theorems := [`Writfold.Core.Invoke.bound_spec, `Writfold.Core.Invoke.bound_pass_iff, `Writfold.Core.Invoke.bound_unread_unknown, `Writfold.Core.Invoke.conflict_never_passes, `Writfold.Core.Conform.invoke_bound_implements], total := some `Writfold.Core.Invoke.bound_spec },
  { fn := `writfold_core.invoke.first_unmet, theorems := [`Writfold.Core.Invoke.first_unmet_loop_spec, `Writfold.Core.Invoke.first_unmet_spec], total := some `Writfold.Core.Invoke.first_unmet_spec },
  { fn := `writfold_core.invoke.prepare, theorems := [`Writfold.Core.Invoke.prepare_spec, `Writfold.Core.Invoke.firstRefusal_not_needs, `Writfold.Core.Invoke.prepare_needs_ok_iff, `Writfold.Core.Invoke.needs_unknown_refused, `Writfold.Core.Invoke.needs_first, `Writfold.Core.Invoke.no_needs_unchanged, `Writfold.Core.Conform.prepare_implements], total := some `Writfold.Core.Invoke.prepare_spec },
  { fn := `writfold_core.units.pairs, theorems := [`Writfold.Core.Units.pairs_inner_spec, `Writfold.Core.Units.pairs_outer_spec, `Writfold.Core.Units.pairs_spec, `Writfold.Core.Units.over_cap_refused, `Writfold.Core.Units.pairs_mem, `Writfold.Core.Units.pairs_sorted, `Writfold.Core.Units.pairs_len, `Writfold.Core.Each.pairs_enumerates, `Writfold.Core.Conform.pairs_implements], total := some `Writfold.Core.Units.pairs_spec },
  { fn := `writfold_core.units.generated, theorems := [`Writfold.Core.Units.generated_covered_iff, `Writfold.Core.Units.absent_universe_never_covered, `Writfold.Core.Units.empty_universe_needs_allow, `Writfold.Core.Conform.generated_implements, `Writfold.Core.Conform.generated_absent_never_covered, `Writfold.Core.Conform.generated_empty_needs_allow], total := some `Writfold.Core.Units.generated_covered_iff },
  { fn := `writfold_core.units.universe, theorems := [`Writfold.Core.Units.universe_first, `Writfold.Core.Units.universeOf_none_iff, `Writfold.Core.Units.universe_ok_iff, `Writfold.Core.Units.unchecked_scope_never_present, `Writfold.Core.Units.passing_iff, `Writfold.Core.Units.partial_manifest_never_present, `Writfold.Core.Units.member_outside_scope_never_present, `Writfold.Core.Conform.universe_implements, `Writfold.Core.Conform.universe_partial_never_present], total := some `Writfold.Core.Units.universe_first },
  { fn := `writfold_core.units.unit_moved, theorems := [`Writfold.Core.Units.unit_first_moved, `Writfold.Core.Units.unit_current_iff, `Writfold.Core.Each.each_unit_current_iff], total := some `Writfold.Core.Units.unit_first_moved },
  { fn := `writfold_core.ground.of_delivery, theorems := [`Writfold.Core.Ground.of_delivery_grounded_iff, `Writfold.Core.Ground.withdrawn_never_grounds, `Writfold.Core.Conform.ground_of_delivery_implements], total := some `Writfold.Core.Ground.of_delivery_grounded_iff },
  { fn := `writfold_core.target.choose, theorems := [`Writfold.Core.Target.choose_spec, `Writfold.Core.Target.other_never_chosen, `Writfold.Core.Target.pin_decides, `Writfold.Core.Target.disagreement_is_ambiguous, `Writfold.Core.Target.first_at_loop_spec, `Writfold.Core.Target.rank_spec, `Writfold.Core.Target.tip_commit_spec, `Writfold.Core.Target.tip_is_spec, `Writfold.Core.Target.firstL_found, `Writfold.Core.Target.chooseOf_remote_facts, `Writfold.Core.Target.chooseOf_remote, `Writfold.Core.Target.agreeL_false, `Writfold.Core.Target.chooseOf_disagree, `Writfold.Core.Target.one_remote_unchanged, `Writfold.Core.Target.choose_in_spec, `Writfold.Core.Target.pin_decides_in, `Writfold.Core.Conform.choose_implements, `Writfold.Core.Conform.choose_in_resolves], total := some `Writfold.Core.Target.choose_spec },
  { fn := `writfold_core.referent.settle, theorems := [`Writfold.Core.Referent.settle_spec, `Writfold.Core.Referent.ambiguous_never_judged, `Writfold.Core.Referent.behind_never_stale, `Writfold.Core.Referent.fresh_survives_behind, `Writfold.Core.Referent.settle_identity, `Writfold.Core.Referent.settle_only_withholds, `Writfold.Core.Referent.settleOf_withholds, `Writfold.Core.Conform.settle_implements], total := some `Writfold.Core.Referent.settle_spec },
]

private def calSpecs_10 : List ClaimSpec := [
  { fn := `writfold_core.referent.judge, theorems := [`Writfold.Core.Referent.judge_spec, `Writfold.Core.Referent.judge_fresh_needs, `Writfold.Core.Referent.judge_refines, `Writfold.Core.Referent.settleOf_refines, `Writfold.Core.Conform.judge_implements, `Writfold.Core.Referent.judge_monotone, `Writfold.Core.Referent.settleOf_settle], total := some `Writfold.Core.Referent.judge_spec },
  { fn := `writfold_core.target.best, theorems := [`Writfold.Core.Target.best_loop_spec, `Writfold.Core.Target.best_spec], total := some `Writfold.Core.Target.best_spec },
  { fn := `writfold_core.target.headless_at, theorems := [`Writfold.Core.Target.headless_at_loop_spec, `Writfold.Core.Target.headless_at_spec], total := some `Writfold.Core.Target.headless_at_spec },
  { fn := `writfold_core.target.first_at, theorems := [`Writfold.Core.Target.first_at_loop_spec, `Writfold.Core.Target.first_at_spec], total := some `Writfold.Core.Target.first_at_spec },
  { fn := `writfold_core.target.agree_at, theorems := [`Writfold.Core.Target.agree_at_loop_spec, `Writfold.Core.Target.agree_at_spec], total := some `Writfold.Core.Target.agree_at_spec },
  { fn := `writfold_core.walk.complete_within, theorems := [`Writfold.Core.Walk.complete_within_iff, `Writfold.Core.Walk.truncated_never_complete, `Writfold.Core.Conform.walk_complete_within_implements, `Writfold.Core.Conform.walk_truncated_never_complete], total := some `Writfold.Core.Walk.complete_within_iff },
  { fn := `writfold_core.account.left, theorems := [`Writfold.Core.Account.left_spec], total := some `Writfold.Core.Account.left_spec },
  { fn := `writfold_core.account.remainder, theorems := [`Writfold.Core.Account.remainder_loop_spec, `Writfold.Core.Account.remainder_spec, `Writfold.Core.Account.judged_never_counts, `Writfold.Core.Account.declared_out_never_counts, `Writfold.Core.Account.append_remainder, `Writfold.Core.Conform.remainder_implements], total := some `Writfold.Core.Account.remainder_spec },
  { fn := `writfold_core.account.whole, theorems := [`Writfold.Core.Account.whole_iff_no_remainder, `Writfold.Core.Conform.whole_implements, `Writfold.Core.Account.remainder_loop_spec], total := some `Writfold.Core.Account.whole_iff_no_remainder },
  { fn := `writfold_core.target.choose_in, theorems := [`Writfold.Core.Target.choose_in_spec, `Writfold.Core.Target.undeclared_is_choose, `Writfold.Core.Target.declared_only_url, `Writfold.Core.Target.declared_never_head, `Writfold.Core.Target.pin_decides_in, `Writfold.Core.Target.rank_spec, `Writfold.Core.Conform.choose_in_implements], total := some `Writfold.Core.Target.choose_in_spec },
  { fn := `writfold_core.guard.require.settled_fact, theorems := [`Writfold.Core.Guard.not_spent_equals_step_fact, `Writfold.Core.Guard.settled_met_iff, `Writfold.Core.Guard.settled_unknown_iff_unread, `Writfold.Core.Conform.settled_fact_implements], total := none },
  { fn := `writfold_core.plan.round.exit, theorems := [`Writfold.Core.Round.loop_step_progress, `Writfold.Core.Round.one_round_is_plain, `Writfold.Core.Round.one_round_never_again, `Writfold.Core.Round.exit_met_iff, `Writfold.Core.Round.exit_again_below_max, `Writfold.Core.Round.exit_spent_iff, `Writfold.Core.Round.all_met_spec, `Writfold.Core.Round.exit_spec, `Writfold.Core.Conform.round_exit_implements, `Writfold.Core.Conform.round_all_met_implements], total := none },
  { fn := `writfold_core.handoff.strict, theorems := [`Writfold.Core.Handoff.complete_evidence_unchanged, `Writfold.Core.Handoff.strict_accepted_iff, `Writfold.Core.Handoff.strict_refused_names_lowest, `Writfold.Core.Handoff.failing_member_refused, `Writfold.Core.Handoff.strict_total, `Writfold.Core.Handoff.strict_spec, `Writfold.Core.Conform.handoff_strict_implements], total := none },
  { fn := `writfold_core.handoff.checked, theorems := [`Writfold.Core.Handoff.handoff_needs_live_receipt, `Writfold.Core.Handoff.live_singleton_accepted, `Writfold.Core.Handoff.accepted_implies_evidence_complete, `Writfold.Core.Handoff.incomplete_evidence_never_accepted, `Writfold.Core.Conform.handoff_checked_implements], total := none },
  { fn := `writfold_core.inventory.unplanned_clean, theorems := [`Writfold.Core.Inventory.unplanned_clean_empty, `Writfold.Core.Inventory.unplanned_clean_total, `Writfold.Core.Inventory.unplanned_clean_iff, `Writfold.Core.Conform.unplanned_clean_implements], total := none },
  { fn := `writfold_core.inventory.lines_clean_over, theorems := [`Writfold.Core.Inventory.lines_clean_over_iff, `Writfold.Core.Inventory.lines_clean_over_incomplete, `Writfold.Core.Conform.lines_clean_over_implements], total := none },
  { fn := `writfold_core.checklist.state, theorems := [`Writfold.Core.Checklist.state_spec, `Writfold.Core.Conform.checklist_state_implements], total := none },
  { fn := `writfold_core.pin.holds, theorems := [`Writfold.Core.Pin.holds_nil, `Writfold.Core.Pin.unheld_never_holds, `Writfold.Core.Pin.holds_spec, `Writfold.Core.Conform.pin_holds_implements], total := none },
  { fn := `writfold_core.catalog.verdict, theorems := [`Writfold.Core.Catalog.verdict_spec, `Writfold.Core.Conform.catalog_verdict_implements], total := some `Writfold.Core.Catalog.verdict_spec },
  { fn := `writfold_core.catalog.plan, theorems := [`Writfold.Core.Catalog.partial_never_patches, `Writfold.Core.Catalog.plan_spec, `Writfold.Core.Catalog.clean_iff, `Writfold.Core.Catalog.invalid_iff, `Writfold.Core.Catalog.plan_total, `Writfold.Core.Conform.catalog_plan_implements, `Writfold.Core.Conform.catalog_partial_never_clean], total := some `Writfold.Core.Catalog.plan_total },
  { fn := `writfold_core.checklist.rollup_under, theorems := [`Writfold.Core.Checklist.checklist_met_iff, `Writfold.Core.Checklist.rollup_under_spec, `Writfold.Core.Checklist.rollup_covered_iff, `Writfold.Core.Checklist.rollup_optional_irrelevant, `Writfold.Core.Conform.rollup_under_implements], total := some `Writfold.Core.Checklist.rollup_under_spec },
  { fn := `writfold_core.graph.plan, theorems := [`Writfold.Core.Graph.delta_eq_full_keyed, `Writfold.Core.Graph.frame, `Writfold.Core.Graph.delta_eq_full, `Writfold.Core.Graph.plan_skip_iff, `Writfold.Core.Graph.plan_delta_iff, `Writfold.Core.Graph.plan_total, `Writfold.Core.Conform.graph_plan_implements], total := some `Writfold.Core.Graph.plan_total },
  { fn := `writfold_core.verdict.decide, theorems := [`Writfold.Core.Verdict.decide_spec, `Writfold.Core.Conform.verdict_decide_implements], total := some `Writfold.Core.Verdict.decide_spec },
  { fn := `writfold_core.verdict.recorded.usable, theorems := [`Writfold.Core.Recorded.usable_spec, `Writfold.Core.Conform.recorded_usable_implements], total := some `Writfold.Core.Recorded.usable_spec },
  { fn := `writfold_core.site.decide, theorems := [`Writfold.Core.Site.closed_pass_iff, `Writfold.Core.Site.decide_spec, `Writfold.Core.Site.judged_unchanged, `Writfold.Core.Site.open_is_today, `Writfold.Core.Site.posture_only_narrows, `Writfold.Core.Conform.site_decide_implements], total := some `Writfold.Core.Site.decide_spec },
  { fn := `writfold_core.site.stricter, theorems := [`Writfold.Core.Site.stricter_assoc, `Writfold.Core.Site.stricter_comm, `Writfold.Core.Site.stricter_open_left, `Writfold.Core.Site.stricter_spec, `Writfold.Core.Conform.site_stricter_implements], total := some `Writfold.Core.Site.stricter_spec },
  { fn := `writfold_core.guard.stop_join, theorems := [`Writfold.Core.StopAudit.stop_join_spec, `Writfold.Core.StopAudit.stop_audit_never_blocks, `Writfold.Core.StopAudit.stop_audit_never_nudges, `Writfold.Core.StopAudit.stop_audit_changes_no_other_rule, `Writfold.Core.StopAudit.stop_enforce_unchanged], total := some `Writfold.Core.StopAudit.stop_join_spec },
  { fn := `writfold_core.guard.stop_spend, theorems := [`Writfold.Core.StopAudit.stop_spend_spec, `Writfold.Core.StopAudit.stop_audit_spends_nothing], total := some `Writfold.Core.StopAudit.stop_spend_spec },
  { fn := `writfold_core.site.block_again, theorems := [`Writfold.Core.Site.block_again_spec, `Writfold.Core.Site.block_bounded, `Writfold.Core.Site.carried_not_blocked], total := some `Writfold.Core.Site.block_again_spec },
  { fn := `writfold_core.site.still_owed, theorems := [`Writfold.Core.Site.still_owed_spec, `Writfold.Core.Site.carried_still_reported], total := some `Writfold.Core.Site.still_owed_spec },
  { fn := `writfold_core.delivery.outbound.left_over, theorems := [`Writfold.Core.Delivery.left_over_spec, `Writfold.Core.Conform.outbound_left_over_implements], total := some `Writfold.Core.Delivery.left_over_spec },
  { fn := `writfold_core.delivery.outbound.contribution, theorems := [`Writfold.Core.Delivery.contribution_spec, `Writfold.Core.Conform.outbound_contribution_implements], total := some `Writfold.Core.Delivery.contribution_spec },
  { fn := `writfold_core.delivery.outbound.outbound, theorems := [`Writfold.Core.Delivery.outbound_loop_spec, `Writfold.Core.Delivery.outbound_spec, `Writfold.Core.Delivery.default_unchanged, `Writfold.Core.Delivery.log_never_decides, `Writfold.Core.Delivery.opaque_is_unclassified, `Writfold.Core.Delivery.local_never_refuses, `Writfold.Core.Delivery.unclassified_pass_iff, `Writfold.Core.Conform.outbound_implements], total := some `Writfold.Core.Delivery.outbound_spec },
  { fn := `writfold_core.claims.fails, theorems := [`Writfold.Core.Claims.fails_spec], total := some `Writfold.Core.Claims.fails_spec },
  { fn := `writfold_core.claims.unsure, theorems := [`Writfold.Core.Claims.unsure_spec], total := some `Writfold.Core.Claims.unsure_spec },
  { fn := `writfold_core.claims.accounted, theorems := [`Writfold.Core.Claims.accounted_loop_spec, `Writfold.Core.Claims.accounted_spec, `Writfold.Core.Claims.accounted_pass_iff, `Writfold.Core.Claims.bare_never_passes, `Writfold.Core.Claims.empty_never_passes, `Writfold.Core.Claims.remainder_is_bare, `Writfold.Core.Claims.tag_is_not_a_citation, `Writfold.Core.Conform.claims_accounted_implements], total := some `Writfold.Core.Claims.accounted_spec },
  { fn := `writfold_core.claims.cited, theorems := [`Writfold.Core.Claims.cited_spec, `Writfold.Core.Claims.below_min_never_passes, `Writfold.Core.Claims.no_min_unchanged, `Writfold.Core.Conform.claims_cited_implements], total := some `Writfold.Core.Claims.cited_spec },
  { fn := `writfold_core.account.member, theorems := [`Writfold.Core.Account.member_spec, `Writfold.Core.Account.read_never_set_aside, `Writfold.Core.Account.set_aside_never_judged, `Writfold.Core.Account.set_aside_needs_present, `Writfold.Core.Account.no_statement_unchanged, `Writfold.Core.Conform.member_implements], total := some `Writfold.Core.Account.member_spec },
  { fn := `writfold_core.account.search, theorems := [`Writfold.Core.Account.search_spec, `Writfold.Core.Conform.search_implements], total := some `Writfold.Core.Account.search_spec },
  { fn := `writfold_core.account.every, theorems := [`Writfold.Core.Account.every_spec, `Writfold.Core.Account.every_counter_unmet, `Writfold.Core.Account.every_partial_not_met, `Writfold.Core.Account.every_dual_search, `Writfold.Core.Conform.every_implements], total := some `Writfold.Core.Account.every_spec },
]

private def calSpecs_11 : List ClaimSpec := [
  { fn := `writfold_core.guard.require.load_counts, theorems := [`Writfold.Core.Conform.load_counts_implements], total := some `Writfold.Core.Conform.load_counts_implements },
  { fn := `writfold_core.guard.require.load_fact, theorems := [`Writfold.Core.Conform.load_fact_implements], total := some `Writfold.Core.Conform.load_fact_implements },
  { fn := `writfold_core.guard.require.closed_when_done, theorems := [`Writfold.Core.Conform.closed_when_done_implements], total := some `Writfold.Core.Conform.closed_when_done_implements },
  { fn := `writfold_core.guard.require.saw_fact, theorems := [`Writfold.Core.Guard.saw_fact_spec, `Writfold.Core.Guard.saw_met_iff, `Writfold.Core.Guard.absence_needs_whole, `Writfold.Core.Guard.unreported_never_quiet, `Writfold.Core.Guard.stale_never_meets, `Writfold.Core.Guard.saw_is_search, `Writfold.Core.Conform.saw_fact_implements], total := some `Writfold.Core.Guard.saw_fact_spec },
  { fn := `writfold_core.guard.applies, theorems := [`Writfold.Core.Guard.applies_spec, `Writfold.Core.Guard.no_agents_unchanged, `Writfold.Core.Guard.skip_needs_told, `Writfold.Core.Guard.doubt_keeps_rule, `Writfold.Core.Guard.excluded_never_applies, `Writfold.Core.Conform.applies_implements], total := some `Writfold.Core.Guard.applies_spec },
  { fn := `writfold_core.guard.require.published_fact, theorems := [`Writfold.Core.Guard.published_spec, `Writfold.Core.Guard.published_met_iff, `Writfold.Core.Guard.unpublished_is_witness, `Writfold.Core.Guard.no_upstream_never_published, `Writfold.Core.Guard.unreadable_never_met, `Writfold.Core.Conform.published_implements], total := some `Writfold.Core.Guard.published_spec },
  { fn := `writfold_core.delivery.parts.parts_match, theorems := [`Writfold.Core.Delivery.parts_match_loop_spec, `Writfold.Core.Delivery.parts_match_spec, `Writfold.Core.Delivery.one_differs_never_matches, `Writfold.Core.Delivery.unread_part_never_matches, `Writfold.Core.Delivery.single_part_unchanged, `Writfold.Core.Delivery.empty_never_matches, `Writfold.Core.Conform.delivery_parts_match_implements], total := some `Writfold.Core.Delivery.parts_match_spec },
  { fn := `writfold_core.catalog.action, theorems := [`Writfold.Core.Catalog.absent_unwanted_kept, `Writfold.Core.Catalog.action_spec, `Writfold.Core.Catalog.create_only_absent, `Writfold.Core.Catalog.foreign_never_written, `Writfold.Core.Catalog.owned_delta_exact, `Writfold.Core.Catalog.replace_remove_only_owned], total := some `Writfold.Core.Catalog.action_spec },
  { fn := `writfold_core.catalog.patches, theorems := [`Writfold.Core.Catalog.patches_spec], total := some `Writfold.Core.Catalog.patches_spec },
  { fn := `writfold_core.graph.affected, theorems := [`Writfold.Core.Graph.affected_iff], total := some `Writfold.Core.Graph.affected_iff },
  { fn := `writfold_core.handoff.item, theorems := [`Writfold.Core.Handoff.itemOf_none_iff, `Writfold.Core.Handoff.item_spec, `Writfold.Core.Handoff.statement_never_passes, `Writfold.Core.Handoff.based_false_never_passes, `Writfold.Core.Handoff.base_differs_named], total := some `Writfold.Core.Handoff.item_spec },
  { fn := `writfold_core.inventory.readable, theorems := [`Writfold.Core.Inventory.readable_spec], total := some `Writfold.Core.Inventory.readable_spec },
  { fn := `writfold_core.plan.round.over, theorems := [`Writfold.Core.Round.over_iff], total := some `Writfold.Core.Round.over_iff },
  { fn := `writfold_core.plan.round.stale, theorems := [`Writfold.Core.Round.newest_round_unchanged, `Writfold.Core.Round.round_stale_total, `Writfold.Core.Round.superseded_never_stale], total := some `Writfold.Core.Round.round_stale_total },
  { fn := `writfold_core.plan.premise.stale, theorems := [`Writfold.Core.Premise.stale_needs_done, `Writfold.Core.Premise.stale_never_current, `Writfold.Core.Premise.stale_refines, `Writfold.Core.Premise.stale_spec, `Writfold.Core.Premise.stale_total, `Writfold.Core.Premise.unheld_premise_stale, `Writfold.Core.Adopt.rebind_keeps_gates_owed, `Writfold.Core.Conform.premise_stale_implements], total := some `Writfold.Core.Premise.stale_total },
  { fn := `writfold_core.plan.adopt.names, theorems := [`Writfold.Core.Adopt.names_total, `Writfold.Core.Adopt.rebind_is_local], total := some `Writfold.Core.Adopt.names_total },
  { fn := `writfold_core.plan.adopt.in_force, theorems := [`Writfold.Core.Adopt.in_force_loop_spec, `Writfold.Core.Adopt.in_force_spec, `Writfold.Core.Adopt.in_force_total], total := some `Writfold.Core.Adopt.in_force_total },
  { fn := `writfold_core.plan.adopt.read, theorems := [`Writfold.Core.Adopt.read_spec, `Writfold.Core.Adopt.read_total, `Writfold.Core.Adopt.rebind_does_not_satisfy_gate, `Writfold.Core.Adopt.rebind_not_mechanical_evidence, `Writfold.Core.Adopt.rebind_preserves_history, `Writfold.Core.Conform.adopt_read_implements], total := some `Writfold.Core.Adopt.read_total },
  { fn := `writfold_core.plan.adopt.check, theorems := [`Writfold.Core.Adopt.check_spec, `Writfold.Core.Adopt.check_total, `Writfold.Core.Adopt.rebind_does_not_rewind, `Writfold.Core.Adopt.rebind_requires_resolved_selection, `Writfold.Core.Conform.adopt_check_implements], total := some `Writfold.Core.Adopt.check_total },
  { fn := `writfold_core.gate.premise.pin, theorems := [`Writfold.Core.GatePremise.gate_premise_unresolved, `Writfold.Core.GatePremise.pin_spec, `Writfold.Core.GatePremise.pin_total, `Writfold.Core.Conform.gate_premise_pin_implements], total := some `Writfold.Core.GatePremise.pin_total },
  { fn := `writfold_core.gate.premise.same_set, theorems := [`Writfold.Core.GatePremise.same_set_spec, `Writfold.Core.GatePremise.same_set_total], total := some `Writfold.Core.GatePremise.same_set_total },
  { fn := `writfold_core.gate.premise.evidence, theorems := [`Writfold.Core.GatePremise.evidence_spec, `Writfold.Core.GatePremise.evidence_total, `Writfold.Core.GatePremise.gate_no_premises_refines, `Writfold.Core.GatePremise.gate_premise_set_bound, `Writfold.Core.GatePremise.gate_premise_unheld_never_current, `Writfold.Core.GatePremise.gate_premises_current, `Writfold.Core.GatePremise.gate_premises_no_bypass, `Writfold.Core.Conform.gate_premise_evidence_implements], total := some `Writfold.Core.GatePremise.evidence_total },
  { fn := `writfold_core.gate.base.pin, theorems := [`Writfold.Core.GateBase.pin_spec, `Writfold.Core.GateBase.base_held_iff, `Writfold.Core.GateBase.base_unresolved_pin, `Writfold.Core.GateBase.pin_total, `Writfold.Core.Conform.gate_base_pin_implements], total := some `Writfold.Core.GateBase.pin_total },
  { fn := `writfold_core.gate.base.evidence, theorems := [`Writfold.Core.GateBase.pins_hold_spec, `Writfold.Core.GateBase.evidence_spec, `Writfold.Core.GateBase.evidence_total, `Writfold.Core.GateBase.base_moved_never_current, `Writfold.Core.GateBase.base_unresolved_never_current, `Writfold.Core.GateBase.declared_base_requires_pin, `Writfold.Core.GateBase.base_only_withholds, `Writfold.Core.GateBase.no_base_unchanged, `Writfold.Core.Conform.gate_base_evidence_implements], total := some `Writfold.Core.GateBase.evidence_total },
  { fn := `writfold_core.gate.base.moved_during, theorems := [`Writfold.Core.GateBase.moved_during_spec, `Writfold.Core.GateBase.moved_during_total], total := some `Writfold.Core.GateBase.moved_during_total },
  { fn := `writfold_core.gate.base.receiver_binds, theorems := [`Writfold.Core.GateBase.receiver_binds_spec, `Writfold.Core.GateBase.receiver_binds_total, `Writfold.Core.GateBase.receiver_base_binds, `Writfold.Core.GateBase.receiver_base_differs_unbound, `Writfold.Core.GateBase.no_receiver_base_unchanged], total := some `Writfold.Core.GateBase.receiver_binds_total },
  { fn := `writfold_core.gate.base.outcome, theorems := [`Writfold.Core.GateBase.outcome_spec, `Writfold.Core.GateBase.outcome_total, `Writfold.Core.GateBase.base_moved_during_run_unknown, `Writfold.Core.GateBase.no_base_move_unchanged, `Writfold.Core.Conform.gate_base_outcome_implements], total := some `Writfold.Core.GateBase.outcome_total },
  { fn := `writfold_core.plan.round.superseded, theorems := [`Writfold.Core.Round.superseded_iff], total := some `Writfold.Core.Round.superseded_iff },
  { fn := `writfold_core.publish.derived, theorems := [`Writfold.Core.Publish.derived_replace_iff], total := some `Writfold.Core.Publish.derived_replace_iff },
  { fn := `writfold_core.publish.repair, theorems := [`Writfold.Core.Publish.drift_never_replaces, `Writfold.Core.Publish.equal_keeps, `Writfold.Core.Publish.repair_replace_iff], total := some `Writfold.Core.Publish.repair_replace_iff },
  { fn := `writfold_core.plan.round.next, theorems := [`Writfold.Core.Round.next_advance_iff, `Writfold.Core.Round.next_again_implies_admissible, `Writfold.Core.Round.next_judge_first, `Writfold.Core.Round.next_report_implies_spent, `Writfold.Core.Round.next_spec], total := some `Writfold.Core.Round.next_spec },
  { fn := `writfold_core.life.change, theorems := [`Writfold.Core.Conform.change_implements, `Writfold.Core.Conform.lifeWayOf_onto, `Writfold.Core.Life.change_spec], total := some `Writfold.Core.Life.change_spec },
  { fn := `writfold_core.runs.way, theorems := [`Writfold.Core.Conform.runStateOf_onto, `Writfold.Core.Conform.runs_way_implements, `Writfold.Core.Runs.reopen_needs_reason, `Writfold.Core.Runs.same_state_unwritten, `Writfold.Core.Runs.way_spec], total := some `Writfold.Core.Runs.way_spec },
  { fn := `writfold_core.runs.state, theorems := [`Writfold.Core.Conform.runs_state_implements, `Writfold.Core.Runs.sidecar_decides, `Writfold.Core.Runs.state_spec, `Writfold.Core.Runs.unreadable_never_open], total := some `Writfold.Core.Runs.state_spec },
  { fn := `writfold_core.vocab.placed, theorems := [`Writfold.Core.Conform.fitOf_onto, `Writfold.Core.Conform.placed_implements, `Writfold.Core.Vocab.free_only_when_undeclared, `Writfold.Core.Vocab.placed_spec], total := some `Writfold.Core.Vocab.placed_spec },
  { fn := `writfold_core.vocab.all, theorems := [`Writfold.Core.Conform.fit_all_implements, `Writfold.Core.Vocab.absent_loop_spec, `Writfold.Core.Vocab.all_spec], total := some `Writfold.Core.Vocab.all_spec },
  { fn := `writfold_core.vocab.admits, theorems := [`Writfold.Core.Conform.fit_admits_implements, `Writfold.Core.Vocab.admits_spec, `Writfold.Core.Vocab.misfit_never_admitted, `Writfold.Core.Vocab.untyped_never_admitted], total := some `Writfold.Core.Vocab.admits_spec },
  { fn := `writfold_core.vocab.conforms, theorems := [`Writfold.Core.Conform.conforms_implements, `Writfold.Core.Vocab.conforms_spec, `Writfold.Core.Vocab.empty_never_conforms], total := some `Writfold.Core.Vocab.conforms_spec },
  { fn := `writfold_core.life.way_of, theorems := [`Writfold.Core.Conform.way_of_implements, `Writfold.Core.Life.final_never_leaves, `Writfold.Core.Life.unlisted_unwritten, `Writfold.Core.Life.way_of_spec], total := some `Writfold.Core.Life.way_of_spec },
  { fn := `writfold_core.vocab.value.valued, theorems := [`Writfold.Core.Conform.valued_implements, `Writfold.Core.Vocab.valued_spec], total := some `Writfold.Core.Vocab.valued_spec },
]

private def calSpecs_12 : List ClaimSpec := [
  { fn := `writfold_core.vocab.value.each, theorems := [`Writfold.Core.Conform.each_fit_implements, `Writfold.Core.Vocab.each_loop_spec, `Writfold.Core.Vocab.each_spec], total := some `Writfold.Core.Vocab.each_spec },
  { fn := `writfold_core.vocab.value.paired, theorems := [`Writfold.Core.Conform.paired_implements, `Writfold.Core.Vocab.paired_loop_spec, `Writfold.Core.Vocab.paired_spec], total := some `Writfold.Core.Vocab.paired_spec },
  { fn := `writfold_core.vocab.absent, theorems := [`Writfold.Core.Vocab.absent_loop_spec, `Writfold.Core.Vocab.absent_spec], total := some `Writfold.Core.Vocab.absent_spec },
  { fn := `writfold_core.vocab.is_a, theorems := [`Writfold.Core.Conform.is_a_implements, `Writfold.Core.Vocab.is_a_loop_spec, `Writfold.Core.Vocab.is_a_spec], total := some `Writfold.Core.Vocab.is_a_spec },
  { fn := `writfold_core.vocab.typed, theorems := [`Writfold.Core.Conform.typed_implements, `Writfold.Core.Vocab.typed_spec, `Writfold.Core.Vocab.unread_value_unknown], total := some `Writfold.Core.Vocab.typed_spec },
  { fn := `writfold_core.vocab.within, theorems := [`Writfold.Core.Vocab.within_spec], total := some `Writfold.Core.Vocab.within_spec },
  { fn := `writfold_core.vocab.scoped, theorems := [`Writfold.Core.Conform.scoped_implements, `Writfold.Core.Vocab.scoped_spec], total := some `Writfold.Core.Vocab.scoped_spec },
  { fn := `writfold_core.vocab.differs, theorems := [`Writfold.Core.Vocab.differs_loop_spec, `Writfold.Core.Vocab.differs_spec], total := some `Writfold.Core.Vocab.differs_spec },
  { fn := `writfold_core.vocab.counted, theorems := [`Writfold.Core.Conform.counted_implements, `Writfold.Core.Vocab.counted_spec, `Writfold.Core.Vocab.excess_never_hidden], total := some `Writfold.Core.Vocab.counted_spec },
  { fn := `writfold_core.passage.pass_named, theorems := [`Writfold.Core.Passage.pass_named_spec, `Writfold.Core.Passage.short_never_clean, `Writfold.Core.Passage.no_names_unchanged, `Writfold.Core.Passage.counted_unchanged, `Writfold.Core.Conform.pass_named_implements], total := some `Writfold.Core.Passage.pass_named_spec },
  { fn := `writfold_core.gate.same_record, theorems := [`Writfold.Core.Gate.same_record_spec], total := some `Writfold.Core.Gate.same_record_spec },
  { fn := `writfold_core.gate.bound_record, theorems := [`Writfold.Core.Gate.bound_record_spec, `Writfold.Core.Gate.record_receipt_other_never_bound, `Writfold.Core.Gate.record_receipt_moved_never_bound, `Writfold.Core.Gate.bound_record_same, `Writfold.Core.Conform.gate_bound_record_implements], total := some `Writfold.Core.Gate.bound_record_spec },
  { fn := `writfold_core.query.compare, theorems := [`Writfold.Core.Query.compare_spec], total := some `Writfold.Core.Query.compare_spec },
  { fn := `writfold_core.query.holds, theorems := [`Writfold.Core.Conform.holds_implements, `Writfold.Core.Query.holds_spec, `Writfold.Core.Query.holds_unread_unknown, `Writfold.Core.Query.holds_text_is_no_integer], total := some `Writfold.Core.Query.holds_spec },
  { fn := `writfold_core.query.negate, theorems := [`Writfold.Core.Conform.negate_implements, `Writfold.Core.Query.negate_spec], total := some `Writfold.Core.Query.negate_spec },
  { fn := `writfold_core.query.matched, theorems := [`Writfold.Core.Conform.matched_implements, `Writfold.Core.Query.matched_loop_spec, `Writfold.Core.Query.matched_spec, `Writfold.Core.Query.matched_unmet_decides, `Writfold.Core.Query.matched_met_only_all], total := some `Writfold.Core.Query.matched_spec },
  { fn := `writfold_core.query.any, theorems := [`Writfold.Core.Conform.any_implements, `Writfold.Core.Query.any_spec, `Writfold.Core.Query.any_unmet_needs_whole], total := some `Writfold.Core.Query.any_spec },
  { fn := `writfold_core.query.expect, theorems := [`Writfold.Core.Conform.expect_implements, `Writfold.Core.Query.expect_spec, `Writfold.Core.Query.expect_none_met_needs_whole], total := some `Writfold.Core.Query.expect_spec },
  { fn := `writfold_core.walk.has_edge, theorems := [`Writfold.Core.Walk.has_edge_loop_spec, `Writfold.Core.Walk.has_edge_spec], total := some `Writfold.Core.Walk.has_edge_spec },
  { fn := `writfold_core.walk.chain, theorems := [`Writfold.Core.Conform.chain_implements, `Writfold.Core.Walk.chain_loop_spec, `Writfold.Core.Walk.chain_spec], total := some `Writfold.Core.Walk.chain_spec },
  { fn := `writfold_core.life.takes, theorems := [`Writfold.Core.Conform.life_takes_implements, `Writfold.Core.Life.takes_spec, `Writfold.Core.Life.none_never_taken], total := some `Writfold.Core.Life.takes_spec },
  { fn := `writfold_core.invariant.at, theorems := [`Writfold.Core.Invariant.at_spec], total := some `Writfold.Core.Invariant.at_spec },
  { fn := `writfold_core.invariant.entered, theorems := [`Writfold.Core.Invariant.entered_loop_spec, `Writfold.Core.Invariant.entered_spec], total := some `Writfold.Core.Invariant.entered_spec },
  { fn := `writfold_core.invariant.grow, theorems := [`Writfold.Core.Invariant.grow_loop_spec, `Writfold.Core.Invariant.grow_spec], total := some `Writfold.Core.Invariant.grow_spec },
  { fn := `writfold_core.invariant.seed, theorems := [`Writfold.Core.Invariant.seed_loop_spec, `Writfold.Core.Invariant.seed_spec], total := some `Writfold.Core.Invariant.seed_spec },
  { fn := `writfold_core.invariant.reach, theorems := [`Writfold.Core.Invariant.reach_loop_total, `Writfold.Core.Invariant.reach_total, `Writfold.Core.Conform.reach_loop_spec, `Writfold.Core.Conform.reach_spec], total := some `Writfold.Core.Invariant.reach_total },
  { fn := `writfold_core.invariant.no_path, theorems := [`Writfold.Core.Invariant.no_path_total, `Writfold.Core.Conform.no_path_implements], total := some `Writfold.Core.Invariant.no_path_total },
  { fn := `writfold_core.invariant.passes_via, theorems := [`Writfold.Core.Invariant.passes_via_total, `Writfold.Core.Conform.passes_via_implements], total := some `Writfold.Core.Invariant.passes_via_total },
  { fn := `writfold_core.invariant.can_finish, theorems := [`Writfold.Core.Invariant.can_finish_loop_total, `Writfold.Core.Invariant.can_finish_total, `Writfold.Core.Invariant.can_finish_loop_spec, `Writfold.Core.Invariant.can_finish_scan_spec, `Writfold.Core.Conform.can_finish_implements], total := some `Writfold.Core.Invariant.can_finish_total },
  { fn := `writfold_core.vocab.live, theorems := [`Writfold.Core.Conform.live_implements, `Writfold.Core.Vocab.closed_never_live, `Writfold.Core.Vocab.live_spec], total := some `Writfold.Core.Vocab.live_spec },
  { fn := `writfold_core.vocab.present, theorems := [`Writfold.Core.Conform.heldOf_onto, `Writfold.Core.Conform.present_implements, `Writfold.Core.Vocab.present_spec], total := some `Writfold.Core.Vocab.present_spec },
  { fn := `writfold_core.vocab.fit_is, theorems := [`Writfold.Core.Conform.fit_is_implements, `Writfold.Core.Vocab.fit_is_spec], total := some `Writfold.Core.Vocab.fit_is_spec },
  { fn := `writfold_core.vocab.link_end, theorems := [`Writfold.Core.Conform.link_end_implements, `Writfold.Core.Vocab.id_decides, `Writfold.Core.Vocab.link_end_spec], total := some `Writfold.Core.Vocab.link_end_spec },
  { fn := `writfold_core.ontology.search.count_id, theorems := [`Writfold.Core.Ontology.cnt_spec, `Writfold.Core.Ontology.count_id_loop_spec, `Writfold.Core.Ontology.count_id_spec], total := some `Writfold.Core.Ontology.count_id_spec },
  { fn := `writfold_core.ontology.search.count_pair, theorems := [`Writfold.Core.Ontology.count_pair_loop_spec, `Writfold.Core.Ontology.count_pair_spec, `Writfold.Core.Ontology.pcnt_spec], total := some `Writfold.Core.Ontology.count_pair_spec },
  { fn := `writfold_core.ontology.search.count_keys, theorems := [`Writfold.Core.Ontology.count_keys_loop_spec, `Writfold.Core.Ontology.count_keys_spec], total := some `Writfold.Core.Ontology.count_keys_spec },
  { fn := `writfold_core.ontology.search.count_kinds, theorems := [`Writfold.Core.Ontology.count_kinds_loop_spec, `Writfold.Core.Ontology.count_kinds_spec], total := some `Writfold.Core.Ontology.count_kinds_spec },
  { fn := `writfold_core.ontology.search.count_relations, theorems := [`Writfold.Core.Ontology.count_relations_loop_spec, `Writfold.Core.Ontology.count_relations_spec], total := some `Writfold.Core.Ontology.count_relations_spec },
  { fn := `writfold_core.ontology.search.count_lifes, theorems := [`Writfold.Core.Ontology.count_lifes_loop_spec, `Writfold.Core.Ontology.count_lifes_spec], total := some `Writfold.Core.Ontology.count_lifes_spec },
  { fn := `writfold_core.ontology.search.kinds_any, theorems := [`Writfold.Core.Ontology.kinds_any_loop_spec, `Writfold.Core.Ontology.kinds_any_spec], total := some `Writfold.Core.Ontology.kinds_any_spec },
]

private def calSpecs_13 : List ClaimSpec := [
  { fn := `writfold_core.ontology.search.relations_any, theorems := [`Writfold.Core.Ontology.relations_any_loop_spec, `Writfold.Core.Ontology.relations_any_spec], total := some `Writfold.Core.Ontology.relations_any_spec },
  { fn := `writfold_core.ontology.search.lifes_any, theorems := [`Writfold.Core.Ontology.lifes_any_loop_spec, `Writfold.Core.Ontology.lifes_any_spec], total := some `Writfold.Core.Ontology.lifes_any_spec },
  { fn := `writfold_core.ontology.search.fields_any, theorems := [`Writfold.Core.Ontology.fields_any_loop_spec, `Writfold.Core.Ontology.fields_any_spec], total := some `Writfold.Core.Ontology.fields_any_spec },
  { fn := `writfold_core.ontology.search.conflict_any, theorems := [`Writfold.Core.Ontology.conflict_any_loop_spec, `Writfold.Core.Ontology.conflict_any_spec], total := some `Writfold.Core.Ontology.conflict_any_spec },
  { fn := `writfold_core.ontology.search.up, theorems := [`Writfold.Core.Ontology.up_loop_spec, `Writfold.Core.Ontology.up_spec], total := some `Writfold.Core.Ontology.up_spec },
  { fn := `writfold_core.ontology.search.climb, theorems := [`Writfold.Core.Ontology.climb_loop_spec, `Writfold.Core.Ontology.climb_spec], total := some `Writfold.Core.Ontology.climb_spec },
  { fn := `writfold_core.ontology.inverted, theorems := [`Writfold.Core.Ontology.inverted_spec], total := some `Writfold.Core.Ontology.inverted_spec },
  { fn := `writfold_core.ontology.differ, theorems := [`Writfold.Core.Ontology.differ_spec], total := some `Writfold.Core.Ontology.differ_spec },
  { fn := `writfold_core.ontology.kind_hit, theorems := [`Writfold.Core.Ontology.kind_hit_spec], total := some `Writfold.Core.Ontology.kind_hit_spec },
  { fn := `writfold_core.ontology.field_hit, theorems := [`Writfold.Core.Ontology.field_hit_spec], total := some `Writfold.Core.Ontology.field_hit_spec },
  { fn := `writfold_core.ontology.end_count, theorems := [`Writfold.Core.Ontology.end_count_spec], total := some `Writfold.Core.Ontology.end_count_spec },
  { fn := `writfold_core.ontology.end_empty, theorems := [`Writfold.Core.Ontology.end_empty_spec], total := some `Writfold.Core.Ontology.end_empty_spec },
  { fn := `writfold_core.ontology.relation_hit, theorems := [`Writfold.Core.Ontology.relation_hit_spec], total := some `Writfold.Core.Ontology.relation_hit_spec },
  { fn := `writfold_core.ontology.listed, theorems := [`Writfold.Core.Ontology.listed_spec], total := some `Writfold.Core.Ontology.listed_spec },
  { fn := `writfold_core.ontology.life_hit, theorems := [`Writfold.Core.Ontology.life_hit_spec], total := some `Writfold.Core.Ontology.life_hit_spec },
  { fn := `writfold_core.ontology.bad, theorems := [`Writfold.Core.Ontology.bad_spec], total := some `Writfold.Core.Ontology.bad_spec },
  { fn := `writfold_core.ontology.well_formed, theorems := [`Writfold.Core.Conform.well_formed_implements, `Writfold.Core.Ontology.normalization_not_empty_success, `Writfold.Core.Ontology.well_formed_spec], total := some `Writfold.Core.Ontology.well_formed_spec },
  { fn := `writfold_core.ontology.candidates.keep, theorems := [`Writfold.Core.Ontology.keep_spec], total := some `Writfold.Core.Ontology.keep_spec },
  { fn := `writfold_core.ontology.candidates.check, theorems := [`Writfold.Core.Conform.wf_alpha_invariant, `Writfold.Core.Conform.wf_check_complete, `Writfold.Core.Conform.wf_check_implements, `Writfold.Core.Conform.wf_check_sound, `Writfold.Core.Conform.wf_fault_witness, `Writfold.Core.Conform.wf_verdict_yes_iff, `Writfold.Core.Ontology.check_spec, `Writfold.Core.Ontology.check_total], total := some `Writfold.Core.Ontology.check_spec },
  { fn := `writfold_core.ontology.candidates.kinds_faults, theorems := [`Writfold.Core.Ontology.kinds_faults_loop_spec, `Writfold.Core.Ontology.kinds_faults_spec], total := some `Writfold.Core.Ontology.kinds_faults_spec },
  { fn := `writfold_core.ontology.candidates.kind_faults, theorems := [`Writfold.Core.Ontology.kind_faults_spec], total := some `Writfold.Core.Ontology.kind_faults_spec },
  { fn := `writfold_core.ontology.candidates.conflict_faults, theorems := [`Writfold.Core.Ontology.conflict_faults_loop_spec, `Writfold.Core.Ontology.conflict_faults_spec], total := some `Writfold.Core.Ontology.conflict_faults_spec },
  { fn := `writfold_core.ontology.candidates.fields_faults, theorems := [`Writfold.Core.Ontology.fields_faults_loop_spec, `Writfold.Core.Ontology.fields_faults_spec], total := some `Writfold.Core.Ontology.fields_faults_spec },
  { fn := `writfold_core.ontology.candidates.field_faults, theorems := [`Writfold.Core.Ontology.field_faults_spec], total := some `Writfold.Core.Ontology.field_faults_spec },
  { fn := `writfold_core.ontology.candidates.words_faults, theorems := [`Writfold.Core.Ontology.words_faults_loop_spec, `Writfold.Core.Ontology.words_faults_spec], total := some `Writfold.Core.Ontology.words_faults_spec },
  { fn := `writfold_core.ontology.candidates.relations_faults, theorems := [`Writfold.Core.Ontology.relations_faults_loop_spec, `Writfold.Core.Ontology.relations_faults_spec], total := some `Writfold.Core.Ontology.relations_faults_spec },
  { fn := `writfold_core.ontology.candidates.relation_faults, theorems := [`Writfold.Core.Ontology.relation_faults_spec], total := some `Writfold.Core.Ontology.relation_faults_spec },
  { fn := `writfold_core.ontology.candidates.ends_faults, theorems := [`Writfold.Core.Ontology.ends_faults_loop_spec, `Writfold.Core.Ontology.ends_faults_spec], total := some `Writfold.Core.Ontology.ends_faults_spec },
  { fn := `writfold_core.ontology.candidates.lifes_faults, theorems := [`Writfold.Core.Ontology.lifes_faults_loop_spec, `Writfold.Core.Ontology.lifes_faults_spec], total := some `Writfold.Core.Ontology.lifes_faults_spec },
  { fn := `writfold_core.ontology.candidates.life_faults, theorems := [`Writfold.Core.Ontology.life_faults_spec], total := some `Writfold.Core.Ontology.life_faults_spec },
  { fn := `writfold_core.ontology.candidates.states_faults, theorems := [`Writfold.Core.Ontology.states_faults_loop_spec, `Writfold.Core.Ontology.states_faults_spec], total := some `Writfold.Core.Ontology.states_faults_spec },
  { fn := `writfold_core.ontology.candidates.edges_faults, theorems := [`Writfold.Core.Ontology.edges_faults_loop_spec, `Writfold.Core.Ontology.edges_faults_spec], total := some `Writfold.Core.Ontology.edges_faults_spec },
  { fn := `writfold_core.ontology.candidates.selfs_faults, theorems := [`Writfold.Core.Ontology.selfs_faults_loop_spec, `Writfold.Core.Ontology.selfs_faults_spec], total := some `Writfold.Core.Ontology.selfs_faults_spec },
  { fn := `writfold_core.ontology.candidates.finals_faults, theorems := [`Writfold.Core.Ontology.finals_faults_loop_spec, `Writfold.Core.Ontology.finals_faults_spec], total := some `Writfold.Core.Ontology.finals_faults_spec },
  { fn := `writfold_core.ontology.candidates.needs_faults, theorems := [`Writfold.Core.Ontology.needs_faults_loop_spec, `Writfold.Core.Ontology.needs_faults_spec], total := some `Writfold.Core.Ontology.needs_faults_spec },
  { fn := `writfold_core.instance.among, theorems := [`Writfold.Core.Instance.among_loop_spec, `Writfold.Core.Instance.among_total], total := some `Writfold.Core.Instance.among_total },
  { fn := `writfold_core.instance.from_is, theorems := [`Writfold.Core.Conform.end_ambiguous_never_one, `Writfold.Core.Conform.from_is_implements, `Writfold.Core.Conform.interpret_end_unique, `Writfold.Core.Instance.from_is_ambiguous_never_met, `Writfold.Core.Instance.from_is_spec, `Writfold.Core.Instance.from_is_total], total := some `Writfold.Core.Instance.from_is_total },
  { fn := `writfold_core.instance.ends_of, theorems := [`Writfold.Core.Conform.ends_of_implements, `Writfold.Core.Instance.ends_of_loop_spec, `Writfold.Core.Instance.ends_of_spec, `Writfold.Core.Instance.ends_of_total], total := some `Writfold.Core.Instance.ends_of_total },
  { fn := `writfold_core.instance.out_atom, theorems := [`Writfold.Core.Conform.out_atom_implements, `Writfold.Core.Instance.out_atom_spec], total := some `Writfold.Core.Instance.out_atom_spec },
  { fn := `writfold_core.instance.count_place, theorems := [`Writfold.Core.Conform.count_place_implements, `Writfold.Core.Instance.count_place_spec], total := some `Writfold.Core.Instance.count_place_spec },
]

private def calSpecs_14 : List ClaimSpec := [
  { fn := `writfold_core.instance.interpret, theorems := [`Writfold.Core.Conform.consume_same_facts_where, `Writfold.Core.Conform.interpret_absence_needs_whole_kb, `Writfold.Core.Conform.interpret_agrees, `Writfold.Core.Interpret.consume_same_facts, `Writfold.Core.Interpret.interpret_invalid_is_remainder, `Writfold.Core.Interpret.interpret_order_free, `Writfold.Core.Interpret.out_none_is_count_misfit, `Writfold.Core.Interpret.resolve_perm, `Writfold.Core.Instance.interpret_absence_needs_whole, `Writfold.Core.Instance.interpret_spec, `Writfold.Core.Instance.interpret_total], total := some `Writfold.Core.Instance.interpret_total },
  { fn := `writfold_core.gate.input.every, theorems := [`Writfold.Core.GateInput.every_loop_spec, `Writfold.Core.GateInput.every_spec, `Writfold.Core.GateInput.every_total], total := some `Writfold.Core.GateInput.every_total },
  { fn := `writfold_core.gate.input.whole, theorems := [`Writfold.Core.GateInput.whole_spec, `Writfold.Core.GateInput.whole_total, `Writfold.Core.GateInput.gate_input_unlisted_never_whole, `Writfold.Core.GateInput.gate_input_unread_never_whole, `Writfold.Core.Conform.gate_input_whole_implements], total := some `Writfold.Core.GateInput.whole_total },
  { fn := `writfold_core.gate.input.held, theorems := [`Writfold.Core.GateInput.held_spec, `Writfold.Core.GateInput.held_total, `Writfold.Core.GateInput.gate_input_membership_drift, `Writfold.Core.GateInput.gate_input_config_drift, `Writfold.Core.GateInput.gate_input_unread_after, `Writfold.Core.Conform.gate_input_held_implements], total := some `Writfold.Core.GateInput.held_total },
  { fn := `writfold_core.gate.input.outcome, theorems := [`Writfold.Core.GateInput.outcome_spec, `Writfold.Core.GateInput.outcome_total, `Writfold.Core.GateInput.gate_input_moved_never_pass, `Writfold.Core.GateInput.gate_input_held_refines, `Writfold.Core.Conform.gate_input_outcome_implements], total := some `Writfold.Core.GateInput.outcome_total },
  { fn := `writfold_core.guard.call.witness, theorems := [`Writfold.Core.Guard.witness_spec, `Writfold.Core.Guard.carried_never_witness, `Writfold.Core.Guard.decide_all_has_witness, `Writfold.Core.Delivery.outbound_has_witness, `Writfold.Core.Conform.witness_implements], total := some `Writfold.Core.Guard.witness_spec },
  { fn := `writfold_core.guard.call.carried, theorems := [`Writfold.Core.Guard.carried_loop_spec, `Writfold.Core.Guard.carried_spec, `Writfold.Core.Conform.carried_implements], total := some `Writfold.Core.Guard.carried_spec },
  { fn := `writfold_core.extent.coverage, theorems := [`Writfold.Core.Extent.coverage_spec, `Writfold.Core.Extent.coverage_total, `Writfold.Core.Extent.untold_never_whole, `Writfold.Core.Extent.whole_iff_all_lines, `Writfold.Core.Conform.coverageTri_onto, `Writfold.Core.Conform.extent_coverage_implements], total := some `Writfold.Core.Extent.coverage_total },
  { fn := `writfold_core.extent.fits, theorems := [`Writfold.Core.Extent.fits_spec, `Writfold.Core.Extent.fits_total], total := some `Writfold.Core.Extent.fits_total },
  { fn := `writfold_core.extent.extend, theorems := [`Writfold.Core.Extent.extend_spec, `Writfold.Core.Extent.extend_total], total := some `Writfold.Core.Extent.extend_total },
  { fn := `writfold_core.extent.chain, theorems := [`Writfold.Core.Extent.chain_loop_spec, `Writfold.Core.Extent.chain_spec, `Writfold.Core.Extent.chain_total, `Writfold.Core.Extent.chain_sound, `Writfold.Core.Extent.chainOf_one, `Writfold.Core.Extent.chain_one_is_coverage, `Writfold.Core.Extent.chain_gap, `Writfold.Core.Conform.coverageTri_chainOf, `Writfold.Core.Conform.extent_chain_implements], total := some `Writfold.Core.Extent.chain_total },
  { fn := `writfold_core.extent.read_witness, theorems := [`Writfold.Core.Extent.read_witness_spec, `Writfold.Core.Extent.read_witness_total, `Writfold.Core.Extent.read_unread_never_current, `Writfold.Core.Extent.read_witness_plain_unchanged, `Writfold.Core.Extent.whole_asked_needs_whole, `Writfold.Core.Conform.read_witness_implements], total := some `Writfold.Core.Extent.read_witness_total },
  { fn := `writfold_core.extent.told, theorems := [`Writfold.Core.Extent.told_loop_spec, `Writfold.Core.Extent.told_spec, `Writfold.Core.Extent.told_total, `Writfold.Core.Extent.cut_last_never_told, `Writfold.Core.Conform.told_implements], total := some `Writfold.Core.Extent.told_total },
  { fn := `writfold_core.listing.each, theorems := [`Writfold.Core.Each.each_loop_spec, `Writfold.Core.Each.each_spec, `Writfold.Core.Each.each_total, `Writfold.Core.Each.each_over_cap_refused, `Writfold.Core.Each.each_mem, `Writfold.Core.Each.each_len, `Writfold.Core.Each.each_enumerates, `Writfold.Core.Conform.each_implements], total := some `Writfold.Core.Each.each_total },
  { fn := `writfold_core.census.has, theorems := [`Writfold.Core.Census.same_spec, `Writfold.Core.Census.has_loop_spec, `Writfold.Core.Census.has_spec, `Writfold.Core.Census.has_total], total := some `Writfold.Core.Census.has_total },
  { fn := `writfold_core.census.holes, theorems := [`Writfold.Core.Census.same_spec, `Writfold.Core.Census.has_loop_spec, `Writfold.Core.Census.has_spec, `Writfold.Core.Census.holes_loop_spec, `Writfold.Core.Census.holes_spec, `Writfold.Core.Conform.census_holes_implements, `Writfold.Core.Census.holes_total], total := some `Writfold.Core.Census.holes_total },
  { fn := `writfold_core.census.whole_fact, theorems := [`Writfold.Core.Conform.whole_fact_implements], total := some `Writfold.Core.Conform.whole_fact_implements },
  { fn := `writfold_core.census.implied, theorems := [`Writfold.Core.Census.implied_by_spec, `Writfold.Core.Census.implied_loop_spec, `Writfold.Core.Census.implied_spec, `Writfold.Core.Conform.census_implied_implements, `Writfold.Core.Census.implied_total], total := some `Writfold.Core.Census.implied_total },
  { fn := `writfold_core.flow.copied, theorems := [`Writfold.Core.Flow.copied_loop_spec, `Writfold.Core.Flow.copied_spec], total := some `Writfold.Core.Flow.copied_spec },
  { fn := `writfold_core.flow.row_rule, theorems := [`Writfold.Core.Flow.copied_loop_spec, `Writfold.Core.Flow.copied_spec, `Writfold.Core.Flow.act_of_spec, `Writfold.Core.Flow.row_rule_spec, `Writfold.Core.Conform.row_rule_implements], total := none },
  { fn := `writfold_core.guard.after.owed, theorems := [`Writfold.Core.After.owed_loop_spec, `Writfold.Core.After.owed_spec, `Writfold.Core.Conform.owed_implements, `Writfold.Core.Conform.unjudged_write_is_reported, `Writfold.Core.Conform.outside_paths_never_reported, `Writfold.Core.Conform.judged_write_not_reported, `Writfold.Core.Conform.other_path_covers_nothing, `Writfold.Core.Conform.report_whole_iff], total := some `Writfold.Core.After.owed_spec },
  { fn := `writfold_core.flow.rule_decision, theorems := [`Writfold.Core.Flow.rule_decision_spec, `Writfold.Core.Conform.rule_decision_implements], total := some `Writfold.Core.Flow.rule_decision_spec },
  { fn := `writfold_core.guard.after.found, theorems := [`Writfold.Core.After.found_spec, `Writfold.Core.Conform.found_implements, `Writfold.Core.Conform.clean_needs_both_states], total := some `Writfold.Core.After.found_spec },
  { fn := `writfold_core.stopactor.stop_applies, theorems := [`Writfold.Core.StopActor.stop_applies_spec, `Writfold.Core.Conform.stop_applies_implements], total := some `Writfold.Core.StopActor.stop_applies_spec },
  { fn := `writfold_core.stopactor.count_of, theorems := [`Writfold.Core.StopActor.count_of_loop_spec, `Writfold.Core.StopActor.count_of_spec, `Writfold.Core.Conform.count_of_implements], total := some `Writfold.Core.StopActor.count_of_spec },
  { fn := `writfold_core.stopactor.with_count, theorems := [`Writfold.Core.StopActor.with_count_loop_spec, `Writfold.Core.StopActor.with_count_spec, `Writfold.Core.Conform.with_count_implements, `Writfold.Core.StopActor.with_count_total], total := some `Writfold.Core.StopActor.with_count_total },
  { fn := `writfold_core.stopactor.spend_for, theorems := [`Writfold.Core.StopActor.spend_for_spec, `Writfold.Core.Conform.spend_for_implements, `Writfold.Core.StopActor.spend_for_total], total := some `Writfold.Core.StopActor.spend_for_total },
  { fn := `writfold_core.guard.stopscope.stop_scope, theorems := [`Writfold.Core.StopScope.is_doubt_spec, `Writfold.Core.StopScope.stop_scope_loop_spec, `Writfold.Core.StopScope.stop_scope_spec, `Writfold.Core.Conform.stop_scope_implements], total := some `Writfold.Core.StopScope.stop_scope_spec },
  { fn := `writfold_core.guard.stopscope.in_stop_scope, theorems := [`Writfold.Core.StopScope.in_stop_scope_spec, `Writfold.Core.Conform.in_stop_scope_implements], total := some `Writfold.Core.StopScope.in_stop_scope_spec },
  { fn := `writfold_core.rulescope.begins, theorems := [`Writfold.Core.RuleScope.begins_loop_spec, `Writfold.Core.RuleScope.begins_spec, `Writfold.Core.RuleScope.begins_total], total := some `Writfold.Core.RuleScope.begins_total },
  { fn := `writfold_core.rulescope.word_names, theorems := [`Writfold.Core.RuleScope.word_names_spec, `Writfold.Core.RuleScope.word_names_total, `Writfold.Core.RuleScope.word_names_exact_iff, `Writfold.Core.RuleScope.word_names_valued_iff, `Writfold.Core.RuleScope.begins_full_iff], total := some `Writfold.Core.RuleScope.word_names_total },
  { fn := `writfold_core.rulescope.listed_names, theorems := [`Writfold.Core.RuleScope.listed_names_loop_spec, `Writfold.Core.RuleScope.listed_names_spec, `Writfold.Core.RuleScope.listed_names_total], total := some `Writfold.Core.RuleScope.listed_names_total },
  { fn := `writfold_core.rulescope.any_listed, theorems := [`Writfold.Core.RuleScope.any_listed_loop_spec, `Writfold.Core.RuleScope.any_listed_spec, `Writfold.Core.RuleScope.any_listed_total, `Writfold.Core.RuleScope.listed_word_spec, `Writfold.Core.RuleScope.valued_word_spec, `Writfold.Core.Conform.readWords_listedIn, `Writfold.Core.Conform.any_listed_implements], total := some `Writfold.Core.RuleScope.any_listed_total },
  { fn := `writfold_core.rulescope.word_fact, theorems := [`Writfold.Core.RuleScope.word_fact_spec, `Writfold.Core.RuleScope.valued_word_is_doubt, `Writfold.Core.RuleScope.exact_word_unchanged, `Writfold.Core.Conform.wordFactF_tri, `Writfold.Core.Conform.word_fact_exact_implements, `Writfold.Core.RuleScope.word_fact_total, `Writfold.Core.RuleScope.word_fact_unread_never_unmet, `Writfold.Core.Conform.readWords_allRead, `Writfold.Core.Conform.word_fact_implements], total := some `Writfold.Core.RuleScope.word_fact_total },
  { fn := `writfold_core.rulescope.in_word_scope, theorems := [`Writfold.Core.RuleScope.in_word_scope_spec, `Writfold.Core.RuleScope.in_word_scope_total, `Writfold.Core.RuleScope.in_word_scope_doubt, `Writfold.Core.RuleScope.in_word_scope_no_keys, `Writfold.Core.RuleScope.in_word_scope_told_lacks, `Writfold.Core.RuleScope.wordFactF_unread, `Writfold.Core.Conform.includedF_tri, `Writfold.Core.Conform.excludedF_tri, `Writfold.Core.Conform.appliesB_tri, `Writfold.Core.Conform.in_word_scope_implements, `Writfold.Core.Conform.words_applies], total := some `Writfold.Core.RuleScope.in_word_scope_total },
  { fn := `writfold_core.rulescope.pattern_takes, theorems := [`Writfold.Core.RuleScope.pattern_takes_spec, `Writfold.Core.RuleScope.pattern_takes_total, `Writfold.Core.RuleScope.takes_exact, `Writfold.Core.RuleScope.takes_only_adds, `Writfold.Core.RuleScope.star_takes_prefix, `Writfold.Core.RuleScope.begins_len_eq], total := some `Writfold.Core.RuleScope.pattern_takes_total },
  { fn := `writfold_core.receiver.origin_fact, theorems := [`Writfold.Core.Receiver.origin_fact_spec, `Writfold.Core.Receiver.origin_fact_total, `Writfold.Core.Conform.originOf_onto, `Writfold.Core.Conform.origin_fact_implements], total := some `Writfold.Core.Receiver.origin_fact_total },
  { fn := `writfold_core.receiver.both_facts, theorems := [`Writfold.Core.Receiver.both_facts_spec, `Writfold.Core.Receiver.both_facts_total, `Writfold.Core.Conform.both_facts_implements], total := some `Writfold.Core.Receiver.both_facts_total },
  { fn := `writfold_core.receiver.received, theorems := [`Writfold.Core.Receiver.received_spec, `Writfold.Core.Receiver.received_total, `Writfold.Core.Receiver.received_candidate_refused, `Writfold.Core.Receiver.received_given_untold, `Writfold.Core.Receiver.received_own_keeps, `Writfold.Core.Conform.received_implements, `Writfold.Core.Conform.received_candidate_never], total := some `Writfold.Core.Receiver.received_total },
  { fn := `writfold_core.planfresh.plan_fact, theorems := [`Writfold.Core.PlanFresh.plan_fact_spec, `Writfold.Core.PlanFresh.plan_fact_total, `Writfold.Core.PlanFresh.stale_step_never_fresh, `Writfold.Core.PlanFresh.unread_plan_never_fresh, `Writfold.Core.PlanFresh.fresh_iff, `Writfold.Core.Conform.lookedRead_onto, `Writfold.Core.Conform.planOf_tri, `Writfold.Core.Conform.plan_fact_implements], total := some `Writfold.Core.PlanFresh.plan_fact_total },
]

private def calSpecs_15 : List ClaimSpec := [
  { fn := `writfold_core.exits.delta, theorems := [`Writfold.Core.Exits.delta_spec, `Writfold.Core.Exits.delta_total, `Writfold.Core.Conform.deltaOf_onto, `Writfold.Core.Conform.delta_implements], total := some `Writfold.Core.Exits.delta_total },
  { fn := `writfold_core.exits.outcome_delta, theorems := [`Writfold.Core.Exits.outcome_delta_spec, `Writfold.Core.Exits.outcome_delta_total, `Writfold.Core.Conform.outcome_delta_implements], total := some `Writfold.Core.Exits.outcome_delta_total },
  { fn := `writfold_core.exits.compare, theorems := [`Writfold.Core.Exits.compare_spec, `Writfold.Core.Exits.compare_total, `Writfold.Core.Conform.compare_implements], total := some `Writfold.Core.Exits.compare_total },
  { fn := `writfold_core.reroute.admit, theorems := [`Writfold.Core.Reroute.admit_spec, `Writfold.Core.Reroute.admit_total, `Writfold.Core.Conform.replan_admit_implements], total := some `Writfold.Core.Reroute.admit_total },
  { fn := `writfold_core.reroute.next, theorems := [`Writfold.Core.Reroute.next_spec, `Writfold.Core.Reroute.next_total, `Writfold.Core.Conform.replan_next_implements], total := some `Writfold.Core.Reroute.next_total },
  { fn := `writfold_core.reroute.segment, theorems := [`Writfold.Core.Reroute.segment_spec, `Writfold.Core.Reroute.segment_total, `Writfold.Core.Conform.replan_segment_implements], total := some `Writfold.Core.Reroute.segment_total },
  { fn := `writfold_core.reroute.inherit, theorems := [`Writfold.Core.Reroute.inherit_spec, `Writfold.Core.Reroute.inherit_total, `Writfold.Core.Conform.replan_inherit_implements], total := some `Writfold.Core.Reroute.inherit_total },
  { fn := `writfold_core.reroute.settled, theorems := [`Writfold.Core.Reroute.settled_spec, `Writfold.Core.Reroute.settled_total, `Writfold.Core.Conform.replan_settled_implements], total := some `Writfold.Core.Reroute.settled_total },
  { fn := `writfold_core.exit_history.slot, theorems := [`Writfold.Core.ExitHistory.slot_spec, `Writfold.Core.ExitHistory.slot_total, `Writfold.Core.Conform.exit_slot_implements], total := some `Writfold.Core.ExitHistory.slot_total },
  { fn := `writfold_core.exit_history.history, theorems := [`Writfold.Core.ExitHistory.history_spec, `Writfold.Core.ExitHistory.history_total, `Writfold.Core.Conform.exit_history_implements], total := some `Writfold.Core.ExitHistory.history_total },
  { fn := `writfold_core.exit_history.partial, theorems := [`Writfold.Core.ExitHistory.partial_spec, `Writfold.Core.ExitHistory.partial_total, `Writfold.Core.Conform.exit_partial_implements], total := some `Writfold.Core.ExitHistory.partial_total },
  { fn := `writfold_core.exit_capture.repository_key, theorems := [`Writfold.Core.ExitCapture.repository_key_spec, `Writfold.Core.ExitCapture.repository_key_total, `Writfold.Core.Conform.repository_key_implements], total := some `Writfold.Core.ExitCapture.repository_key_total },
  { fn := `writfold_core.exit_capture.capture_exit, theorems := [`Writfold.Core.ExitCapture.capture_exit_spec, `Writfold.Core.ExitCapture.capture_exit_total, `Writfold.Core.Conform.capture_exit_implements], total := some `Writfold.Core.ExitCapture.capture_exit_total },
  { fn := `writfold_core.exit_inputs.blob_for, theorems := [`Writfold.Core.ExitInputs.blob_for_spec, `Writfold.Core.ExitInputs.blob_for_total], total := some `Writfold.Core.ExitInputs.blob_for_total },
  { fn := `writfold_core.exit_inputs.exit_inputs, theorems := [`Writfold.Core.ExitInputs.exit_inputs_loop_spec, `Writfold.Core.ExitInputs.exit_inputs_spec, `Writfold.Core.ExitInputs.exit_inputs_total, `Writfold.Core.Conform.exit_inputs_implements], total := some `Writfold.Core.ExitInputs.exit_inputs_total },
  { fn := `writfold_core.exit_binding.bind_exit, theorems := [`Writfold.Core.ExitBinding.bind_exit_spec, `Writfold.Core.ExitBinding.bind_exit_total, `Writfold.Core.Conform.bind_exit_implements, `Writfold.Core.Conform.compare_bound_exits], total := some `Writfold.Core.ExitBinding.bind_exit_total },
  { fn := `writfold_core.readings.binding, theorems := [`Writfold.Core.Drift.binding_spec, `Writfold.Core.Drift.binding_total, `Writfold.Core.Drift.binding_unresolved, `Writfold.Core.Drift.binding_partial_iff, `Writfold.Core.Conform.drift_binding_implements], total := some `Writfold.Core.Drift.binding_total },
  { fn := `writfold_core.readings.evidence, theorems := [`Writfold.Core.Drift.evidence_spec, `Writfold.Core.Drift.evidence_total, `Writfold.Core.Drift.current_iff, `Writfold.Core.Drift.witness_survives_gap, `Writfold.Core.Drift.detail_independent, `Writfold.Core.Conform.drift_evidence_implements, `Writfold.Core.Conform.drift_keeps_history], total := some `Writfold.Core.Drift.evidence_total },
  { fn := `writfold_core.conflict.live, theorems := [`Writfold.Core.Conflict.live_spec, `Writfold.Core.Conflict.live_total, `Writfold.Core.Conform.conflict_live_implements], total := some `Writfold.Core.Conflict.live_total },
  { fn := `writfold_core.conflict.scope, theorems := [`Writfold.Core.Conflict.scope_spec, `Writfold.Core.Conflict.scope_total, `Writfold.Core.Conform.conflict_scope_implements], total := some `Writfold.Core.Conflict.scope_total },
  { fn := `writfold_core.conflict.resolve, theorems := [`Writfold.Core.Conflict.resolve_spec, `Writfold.Core.Conflict.resolve_total, `Writfold.Core.Conflict.declared_iff, `Writfold.Core.Conform.disputeOriginOf_onto, `Writfold.Core.Conform.findingOf_onto, `Writfold.Core.Conform.conflict_resolve_implements], total := some `Writfold.Core.Conflict.resolve_total },
  { fn := `writfold_core.conflict.report, theorems := [`Writfold.Core.Conflict.report_spec, `Writfold.Core.Conflict.report_total, `Writfold.Core.Conflict.witness_survives, `Writfold.Core.Conflict.absence_needs_scan, `Writfold.Core.Conflict.hidden_partial, `Writfold.Core.Conform.conflict_report_implements], total := some `Writfold.Core.Conflict.report_total },
  { fn := `writfold_core.ontology.asset_fields.field_problem, theorems := [`Writfold.Core.AssetFields.field_problem_loop_spec, `Writfold.Core.AssetFields.field_problem_spec, `Writfold.Core.AssetFields.field_problem_total, `Writfold.Core.Conform.asset_fields_implements], total := some `Writfold.Core.AssetFields.field_problem_total },
  { fn := `writfold_core.route.listed, theorems := [`Writfold.Core.Route.listed_spec, `Writfold.Core.Route.listed_total], total := some `Writfold.Core.Route.listed_total },
  { fn := `writfold_core.route.permutation, theorems := [`Writfold.Core.Route.permutation_loop_spec, `Writfold.Core.Route.permutation_spec, `Writfold.Core.Route.permutation_total, `Writfold.Core.Conform.permutation_implements], total := some `Writfold.Core.Route.permutation_total },
  { fn := `writfold_core.native.tool_root.fit, theorems := [`Writfold.Core.Conform.tool_root_fit_implements], total := some `Writfold.Core.Conform.tool_root_fit_implements },
  { fn := `writfold_core.native.tool_root.hear, theorems := [`Writfold.Core.Conform.tool_root_hear_implements], total := some `Writfold.Core.Conform.tool_root_hear_implements },
  { fn := `writfold_core.native.tool_root.offers, theorems := [`Writfold.Core.Conform.tool_root_offers_implements], total := some `Writfold.Core.Conform.tool_root_offers_implements },
  { fn := `writfold_core.native.tool_root.binds, theorems := [`Writfold.Core.Conform.tool_root_binds_implements], total := some `Writfold.Core.Conform.tool_root_binds_implements },
  { fn := `writfold_core.native.stopped.uncertain, theorems := [`Writfold.Core.Conform.stopped_uncertain_implements], total := some `Writfold.Core.Conform.stopped_uncertain_implements },
  { fn := `writfold_core.native.absent.seat, theorems := [`Writfold.Core.Conform.absent_seat_implements], total := some `Writfold.Core.Conform.absent_seat_implements },
  { fn := `writfold_core.native.absent.had_operator, theorems := [`Writfold.Core.Conform.absent_had_operator_implements], total := some `Writfold.Core.Conform.absent_had_operator_implements },
  { fn := `writfold_core.native.absent.start, theorems := [`Writfold.Core.Conform.absent_start_implements], total := some `Writfold.Core.Conform.absent_start_implements },
  { fn := `writfold_core.native.absent.counts, theorems := [`Writfold.Core.Conform.absent_counts_implements], total := some `Writfold.Core.Conform.absent_counts_implements },
  { fn := `writfold_core.native.absent.picks, theorems := [`Writfold.Core.Conform.absent_picks_implements], total := some `Writfold.Core.Conform.absent_picks_implements },
  { fn := `writfold_core.native.absent.question, theorems := [`Writfold.Core.Conform.absent_question_implements], total := some `Writfold.Core.Conform.absent_question_implements },
  { fn := `writfold_core.native.asked.takes, theorems := [`Writfold.Core.Conform.asked_takes_implements], total := some `Writfold.Core.Conform.asked_takes_implements },
  { fn := `writfold_core.native.asked.raise_at, theorems := [`Writfold.Core.Conform.asked_raise_at_implements], total := some `Writfold.Core.Conform.asked_raise_at_implements },
  { fn := `writfold_core.native.asked.keeps, theorems := [`Writfold.Core.Conform.asked_keeps_implements], total := some `Writfold.Core.Conform.asked_keeps_implements },
  { fn := `writfold_core.native.asked.shape, theorems := [`Writfold.Core.Conform.asked_shape_implements], total := some `Writfold.Core.Conform.asked_shape_implements },
]

private def calSpecs_16 : List ClaimSpec := [
  { fn := `writfold_core.native.asked.pick_ok, theorems := [`Writfold.Core.Conform.asked_pick_ok_implements], total := some `Writfold.Core.Conform.asked_pick_ok_implements },
  { fn := `writfold_core.native.asked.count_ok, theorems := [`Writfold.Core.Conform.asked_count_ok_implements], total := some `Writfold.Core.Conform.asked_count_ok_implements },
  { fn := `writfold_core.native.asked.typed_ok, theorems := [`Writfold.Core.Conform.asked_typed_ok_implements], total := some `Writfold.Core.Conform.asked_typed_ok_implements },
  { fn := `writfold_core.native.model.efforts.both, theorems := [`Writfold.Core.Conform.model_both_implements], total := some `Writfold.Core.Conform.model_both_implements },
  { fn := `writfold_core.native.model.efforts.takes, theorems := [`Writfold.Core.Conform.model_takes_implements], total := some `Writfold.Core.Conform.model_takes_implements },
  { fn := `writfold_core.native.model.efforts.open, theorems := [`Writfold.Core.Conform.model_open_implements], total := some `Writfold.Core.Conform.model_open_implements },
  { fn := `writfold_core.native.model.efforts.least, theorems := [`Writfold.Core.Conform.model_least_implements], total := some `Writfold.Core.Conform.model_least_implements },
  { fn := `writfold_core.native.model.row, theorems := [`Writfold.Core.Conform.model_row_implements, `Writfold.Core.Conform.model_row_loop_spec], total := some `Writfold.Core.Conform.model_row_implements },
  { fn := `writfold_core.native.model.kept, theorems := [`Writfold.Core.Conform.model_kept_implements], total := some `Writfold.Core.Conform.model_kept_implements },
  { fn := `writfold_core.native.model.narrow, theorems := [`Writfold.Core.Conform.model_narrow_implements, `Writfold.Core.Conform.model_narrow_loop_spec], total := some `Writfold.Core.Conform.model_narrow_implements },
  { fn := `writfold_core.native.model.own, theorems := [`Writfold.Core.Conform.model_own_implements], total := some `Writfold.Core.Conform.model_own_implements },
  { fn := `writfold_core.native.model.usable, theorems := [`Writfold.Core.Conform.model_usable_implements], total := some `Writfold.Core.Conform.model_usable_implements },
  { fn := `writfold_core.native.model.others, theorems := [`Writfold.Core.Conform.model_others_implements, `Writfold.Core.Conform.model_others_loop_spec], total := some `Writfold.Core.Conform.model_others_implements },
  { fn := `writfold_core.native.model.model, theorems := [`Writfold.Core.Conform.model_pick_implements], total := some `Writfold.Core.Conform.model_pick_implements },
  { fn := `writfold_core.native.model.inherited, theorems := [`Writfold.Core.Conform.model_inherited_implements], total := some `Writfold.Core.Conform.model_inherited_implements },
  { fn := `writfold_core.native.model.profiles, theorems := [`Writfold.Core.Conform.model_profiles_implements], total := some `Writfold.Core.Conform.model_profiles_implements },
  { fn := `writfold_core.native.model.sent, theorems := [`Writfold.Core.Conform.model_sent_implements], total := some `Writfold.Core.Conform.model_sent_implements },
  { fn := `writfold_core.native.model.refused, theorems := [`Writfold.Core.Conform.model_refused_implements], total := some `Writfold.Core.Conform.model_refused_implements },
  { fn := `writfold_core.native.model.choose, theorems := [`Writfold.Core.Conform.model_choose_implements], total := some `Writfold.Core.Conform.model_choose_implements },
  { fn := `writfold_core.native.approval.unsaid, theorems := [`Writfold.Core.Conform.approval_unsaid_implements], total := some `Writfold.Core.Conform.approval_unsaid_implements },
  { fn := `writfold_core.native.approval.worded, theorems := [`Writfold.Core.Conform.approval_worded_implements], total := some `Writfold.Core.Conform.approval_worded_implements },
  { fn := `writfold_core.native.mode.rank, theorems := [`Writfold.Core.Conform.mode_rank_implements], total := some `Writfold.Core.Conform.mode_rank_implements },
  { fn := `writfold_core.native.mode.stricter, theorems := [`Writfold.Core.Conform.mode_stricter_implements], total := some `Writfold.Core.Conform.mode_stricter_implements },
  { fn := `writfold_core.native.mode.within, theorems := [`Writfold.Core.Conform.mode_within_implements], total := some `Writfold.Core.Conform.mode_within_implements },
  { fn := `writfold_core.native.mode.ceiling, theorems := [`Writfold.Core.Conform.mode_ceiling_implements], total := some `Writfold.Core.Conform.mode_ceiling_implements },
  { fn := `writfold_core.native.mode.operator, theorems := [`Writfold.Core.Conform.mode_operator_implements], total := some `Writfold.Core.Conform.mode_operator_implements },
  { fn := `writfold_core.native.mode.in_cycle, theorems := [`Writfold.Core.Conform.mode_in_cycle_implements], total := some `Writfold.Core.Conform.mode_in_cycle_implements },
  { fn := `writfold_core.native.mode.keeps, theorems := [`Writfold.Core.Conform.mode_keeps_implements], total := some `Writfold.Core.Conform.mode_keeps_implements },
  { fn := `writfold_core.native.mode.next, theorems := [`Writfold.Core.Conform.mode_next_implements], total := some `Writfold.Core.Conform.mode_next_implements },
  { fn := `writfold_core.native.mode.switch, theorems := [`Writfold.Core.Conform.mode_switch_implements], total := some `Writfold.Core.Conform.mode_switch_implements },
  { fn := `writfold_core.native.mode.start, theorems := [`Writfold.Core.Conform.mode_start_implements], total := some `Writfold.Core.Conform.mode_start_implements },
  { fn := `writfold_core.native.mode.resume, theorems := [`Writfold.Core.Conform.mode_resume_implements], total := some `Writfold.Core.Conform.mode_resume_implements },
  { fn := `writfold_core.native.mode.child_mode, theorems := [`Writfold.Core.Conform.mode_child_mode_implements], total := some `Writfold.Core.Conform.mode_child_mode_implements },
]

/-- Pure math / stdlib / constructor-disjointness companion lemmas audited by
`Audit.lean` that have no extracted-code dependency and cannot be falsified
by replacing a single project function with a constant. -/
def pureMathHelpers : List Name := [
  `Writfold.Core.Find.emb_first,
  `Writfold.Core.Order.lex_irrefl,
  `Writfold.Core.Order.lex_trans,
  `Writfold.Core.Order.lex_total,
  `Writfold.Core.Each.pairs_one_owes_nothing,
  `Writfold.Core.Round.again_advance_exclusive,
  `Writfold.Core.Conform.endpointOf_onto,
  `Writfold.Core.Each.range_enumerates,
]

def calChunks : List (List ClaimSpec) := [calSpecs_0, calSpecs_1, calSpecs_2, calSpecs_3, calSpecs_4, calSpecs_5, calSpecs_6, calSpecs_7, calSpecs_8, calSpecs_9, calSpecs_10, calSpecs_11, calSpecs_12, calSpecs_13, calSpecs_14, calSpecs_15, calSpecs_16]

run_cmd runWritfoldCalibration `Extracted [`Writfold, `Calculus] calChunks

end Writfold.Calibrate
