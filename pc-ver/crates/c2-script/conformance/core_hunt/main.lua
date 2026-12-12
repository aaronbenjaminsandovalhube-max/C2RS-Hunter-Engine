-- Conformance: the core API inside a hunt (the hunter, the ground, creatures, the spawn and kill events).
-- The harness starts a hunt on the first map. Prints TEST PASS / TEST FAIL per check and TEST DONE at the end.

local function check(name, ok, got)
  if ok then
    print("TEST PASS " .. name)
  else
    print("TEST FAIL " .. name .. ": " .. tostring(got))
  end
end

local spawned, killed = {}, {}
on("spawn", function(e) spawned[#spawned + 1] = e.creature end)
on("kill", function(e) killed[#killed + 1] = e end)

local function run()
  check("game.inHunt", game.inHunt() == true, game.inHunt())

  -- the hunter, in the shared world frame: x from 0 to 262144, z from 0 to -262144, 128 units = 1 m
  local x, y, z = player.pos()
  check("player.pos", type(x) == "number" and x >= 0 and x <= 262144 and z <= 0 and z >= -262144,
    ("%s %s %s"):format(x, y, z))
  local ground = world.ground(x, z)
  check("world.ground", type(ground) == "number" and math.abs(y - ground) < 2000, ("eye %s, ground %s"):format(y, ground))
  check("player.alive", player.alive() == true)
  check("player.health", type(player.health()) == "number" and player.health() > 0, player.health())
  check("player.yaw", type(player.yaw()) == "number", player.yaw())

  -- a species the game has, whichever game it is
  local list = world.species()
  local first = type(list) == "table" and list[1]
  local id = first and first.id
  check("world.species", id ~= nil and type(first.name) == "string", inspect(first))
  if not id then print("TEST DONE") return end

  local before = world.count()
  local c = world.spawnNear(id, 3000)
  check("world.spawnNear", c ~= nil and c.valid and c.alive, id)
  if not c then print("TEST DONE") return end
  check("spawn.event", #spawned > 0 and spawned[#spawned].index == c.index, #spawned)
  check("world.count", world.count() == before + 1, ("%d to %d"):format(before, world.count()))
  local d = math.sqrt((c.x - x) ^ 2 + (c.z - z) ^ 2)
  check("creature.position", d > 1500 and d < 4500, d)
  check("creature.fields", type(c.health) == "number" and c.species ~= nil and type(c.name) == "string",
    inspect({c.health, c.species, c.name}))

  c:kill()
  timer.after(0.5, function()
    check("creature.kill", c.alive == false, c.alive)
    check("kill.event", #killed > 0 and killed[#killed].creature.index == c.index, #killed)
    print("TEST DONE")
  end)
end

-- give the game a moment to place its own creatures first
on("hunt_start", function() timer.after(2, run) end)
