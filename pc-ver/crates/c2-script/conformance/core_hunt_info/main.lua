-- Conformance: what a script knows about the running hunt (the map, the time of day, the licensed species, credits,
-- trophies, statistics, the ships) and the session rules (hunt.rules). The harness starts a hunt on the first map.
-- Prints TEST PASS / TEST FAIL per check and TEST DONE at the end.

local function check(name, ok, got)
  if ok then
    print("TEST PASS " .. name)
  else
    print("TEST FAIL " .. name .. ": " .. tostring(got))
  end
end

local function near(a, b, eps)
  return type(a) == "number" and type(b) == "number" and math.abs(a - b) <= (eps or 1e-3)
end

local function has(list, value)
  for _, v in ipairs(list or {}) do
    if v == value then return true end
  end
  return false
end

local function isCount(n)
  return math.type(n) == "integer" and n >= 0
end

-- runs one step; an error in it is a failed check, and the test goes on
local function step(name, fn)
  local ok, err = pcall(fn)
  if not ok then check(name, false, "error " .. tostring(err)) end
end

local function info()
  check("game.stage", game.inHunt() == true and game.stage() == "hunt", game.stage())
  check("game.area", isCount(game.area()) and game.area() <= 6, game.area())
  local t = world.time()
  check("world.time", has({"dawn", "day", "night"}, t), t)
  check("game.paused", game.paused() == false and type(game.dt()) == "number" and game.dt() >= 0, game.dt())

  -- the species of the hunt: at least one of them is a creature of world.species()
  local licensed = hunt.licensed()
  local creature
  for _, id in ipairs(licensed or {}) do
    for _, s in ipairs(world.species()) do
      if s.id == id then creature = creature or id end
    end
  end
  check("hunt.licensed", type(licensed) == "table" and #licensed >= 1 and creature ~= nil, inspect(licensed))

  -- nothing taken or shot yet
  check("hunt.trophies", hunt.trophyCount() == 0 and type(hunt.trophies()) == "table" and #hunt.trophies() == 0,
    hunt.trophyCount())
  local shots, hits = game.shots()
  check("game.shots", shots == 0 and hits == 0, ("%s %s"):format(shots, hits))
  local s = hunt.stats()
  check("hunt.stats", type(s) == "table" and s.shots == 0 and s.hits == 0 and type(s.timeAlive) == "number"
    and s.timeAlive > 0 and type(s.distanceWalked) == "number" and type(s.weapons) == "table",
    inspect(s, 1))
  check("hunt.survive", hunt.survive() == nil, inspect(hunt.survive()))
  local ship = hunt.ship()
  check("hunt.ship", type(ship) == "table" and ship.state == "idle", inspect(ship, 1))
  local supply = hunt.supply()
  check("hunt.supply", type(supply) == "table" and supply.state == "none" and supply.bag == "none", inspect(supply, 1))

  -- counters a script may set: read, set, read back, put back
  local credits = hunt.credits()
  check("hunt.credits", isCount(credits) and hunt.credits(credits + 7) == credits + 7 and hunt.credits() == credits + 7,
    hunt.credits())
  hunt.credits(credits)
  local resupplies = hunt.resupplies()
  check("hunt.resupplies", isCount(resupplies) and hunt.resupplies(resupplies + 1) == resupplies + 1
    and hunt.resupplies() == resupplies + 1, hunt.resupplies())
  hunt.resupplies(resupplies)
  local relocations = hunt.relocations()
  if relocations == nil then
    check("hunt.relocations", hunt.relocations() == nil)
  else
    check("hunt.relocations", isCount(relocations) and hunt.relocations(relocations + 1) == relocations + 1,
      hunt.relocations())
    hunt.relocations(relocations)
  end
  local cooldown = hunt.relocateCooldown()
  check("hunt.relocateCooldown", type(cooldown) == "number" and cooldown >= 0 and near(hunt.relocateCooldown(12), 12)
    and near(hunt.relocateCooldown(), 12), hunt.relocateCooldown())
  hunt.relocateCooldown(cooldown)
  local callCooldown = hunt.callCooldown()
  check("hunt.callCooldown", type(callCooldown) == "number" and callCooldown >= 0 and near(hunt.callCooldown(2), 2)
    and near(hunt.callCooldown(), 2), hunt.callCooldown())
  hunt.callCooldown(callCooldown)
  local call = hunt.call()
  check("hunt.call", (call == nil or type(call) == "string") and hunt.call(creature) == creature
    and hunt.call() == creature, ("%s, then %s"):format(call, hunt.call()))
  if call then hunt.call(call) end
end

local function rules()
  local r = hunt.rules
  check("hunt.rules.read", type(r.relocateDelay) == "number" and r.relocateDelay > 0
    and type(r.evacuateDelay) == "number" and r.evacuateDelay > 0
    and type(r.resupplyThreshold) == "number" and r.resupplyThreshold >= 0 and r.resupplyThreshold <= 1
    and type(r.resupplyInWater) == "boolean" and type(r.scoreMultiplier) == "number" and r.scoreMultiplier > 0
    and type(r.unlicensedScore) == "number" and type(r.comboBonus) == "number"
    and math.type(r.flyerCredits) == "integer",
    inspect({r.relocateDelay, r.evacuateDelay, r.resupplyThreshold, r.resupplyInWater, r.scoreMultiplier}))
  check("hunt.rules.bonuses", type(r.bonusCamouflage) == "number" and type(r.bonusScent) == "number"
    and type(r.bonusTranquilizer) == "number" and type(r.bonusNoRadar) == "number",
    inspect({r.bonusCamouflage, r.bonusScent, r.bonusTranquilizer, r.bonusNoRadar}))

  local delay, multiplier, water = r.relocateDelay, r.scoreMultiplier, r.resupplyInWater
  r.relocateDelay = 30
  r.scoreMultiplier = 2
  r.resupplyInWater = not water
  check("hunt.rules.write", near(r.relocateDelay, 30) and near(r.scoreMultiplier, 2) and r.resupplyInWater == not water,
    inspect({r.relocateDelay, r.scoreMultiplier, r.resupplyInWater}))
  r.relocateDelay, r.scoreMultiplier, r.resupplyInWater = delay, multiplier, water
  check("hunt.rules.restore", near(r.relocateDelay, delay) and near(r.scoreMultiplier, multiplier)
    and r.resupplyInWater == water)

  -- a balance value of the session: the same as the rule that names it
  local bonus = hunt.balance("SCORE_BONUS_CAMOUFLAGE")
  check("hunt.balance", type(bonus) == "number" and near(bonus, r.bonusCamouflage),
    ("%s %s"):format(bonus, r.bonusCamouflage))
  local set = hunt.balance("SCORE_BONUS_CAMOUFLAGE", bonus + 5)
  check("hunt.balance.set", near(set, bonus + 5) and near(hunt.balance("SCORE_BONUS_CAMOUFLAGE"), bonus + 5)
    and near(r.bonusCamouflage, bonus + 5), ("%s %s"):format(set, r.bonusCamouflage))
  hunt.balance("SCORE_BONUS_CAMOUFLAGE", nil)
  check("hunt.balance.reset", near(hunt.balance("SCORE_BONUS_CAMOUFLAGE"), bonus),
    hunt.balance("SCORE_BONUS_CAMOUFLAGE"))
end

check("game.inHunt.menu", game.inHunt() == false, game.inHunt())

on("hunt_start", function()
  timer.after(1, function()
    step("info", info)
    step("rules", rules)
    print("TEST DONE")
  end)
end)
