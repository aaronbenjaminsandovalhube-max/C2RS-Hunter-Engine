-- Conformance: the Lua extras (math, string and table helpers), keys, mods, sound, inspect, class, load.
-- Runs from the main menu and presses no key. Prints TEST PASS / TEST FAIL per check and TEST DONE at the end.

local function check(name, ok, got)
  if ok then
    print("TEST PASS " .. name)
  else
    print("TEST FAIL " .. name .. ": " .. tostring(got))
  end
end

local function near(a, b, eps)
  return type(a) == "number" and type(b) == "number" and math.abs(a - b) <= (eps or 1e-6)
end

local function same(list, expected)
  if type(list) ~= "table" or #list ~= #expected then return false end
  for i, v in ipairs(expected) do
    if list[i] ~= v then return false end
  end
  return true
end

local function sorted(list)
  local copy = {}
  for i, v in ipairs(list) do copy[i] = v end
  table.sort(copy, function(a, b) return tostring(a) < tostring(b) end)
  return copy
end

-- runs one step; an error in it is a failed check, and the test goes on
local function step(name, fn)
  local ok, err = pcall(fn)
  if not ok then check(name, false, "error " .. tostring(err)) end
end

-- math: yaw 0 looks along -z, 90 along +x, 180 along +z
step("math", function()
  check("math.clamp", math.clamp(5, 0, 3) == 3 and math.clamp(-1, 0, 3) == 0 and math.clamp(2, 0, 3) == 2)
  check("math.lerp", near(math.lerp(0, 10, 0.25), 2.5) and near(math.lerp(4, 8, 1), 8), math.lerp(0, 10, 0.25))
  check("math.round", math.round(2.6) == 3 and math.round(17, 5) == 15 and near(math.round(0.26, 0.1), 0.3),
    ("%s %s %s"):format(math.round(2.6), math.round(17, 5), math.round(0.26, 0.1)))
  check("math.sign", math.sign(-3) == -1 and math.sign(0) == 0 and math.sign(2.5) == 1)
  check("math.dist", near(math.dist(0, 0, 3, 4), 5) and near(math.dist3(0, 0, 0, 1, 2, 2), 3))
  check("math.yaw", near(math.angleDiff(math.yaw(0, 0, 1, 0), 90), 0)
    and near(math.angleDiff(math.yaw(0, 0, 0, -1), 0), 0)
    and near(math.angleDiff(math.yaw(0, 0, 0, 1), 180), 0) and near(math.angleDiff(math.yaw(0, 0, -1, 0), 270), 0),
    ("%s %s %s %s"):format(math.yaw(0, 0, 1, 0), math.yaw(0, 0, 0, -1), math.yaw(0, 0, 0, 1), math.yaw(0, 0, -1, 0)))
  local ex, ez = math.forward(90)
  local nx, nz = math.forward(0)
  check("math.forward", near(ex, 1) and near(ez, 0) and near(nx, 0) and near(nz, -1),
    ("%s %s %s %s"):format(ex, ez, nx, nz))
  check("math.angleDiff", near(math.angleDiff(350, 10), 20) and near(math.angleDiff(10, 350), -20)
    and math.abs(math.angleDiff(0, 180)) == 180,
    ("%s %s"):format(math.angleDiff(350, 10), math.angleDiff(10, 350)))
end)

step("string", function()
  check("string.split", same(string.split("a,b,c", ","), {"a", "b", "c"})
    and same(string.split("x.y", ".", true), {"x", "y"}),
    inspect(string.split("a,b,c", ",")))
  check("string.trim", string.trim("  hi there \t") == "hi there", string.trim("  hi there \t"))
  check("string.startsWith", string.startsWith("herbivores", "herb") and not string.startsWith("herbivores", "vores")
    and string.endsWith("herbivores", "vores") and not string.endsWith("herbivores", "herb"))
end)

step("table", function()
  local inner = {1, 2}
  local t = {a = 1, inner = inner}
  local copy = table.copy(t)
  check("table.copy", copy ~= t and copy.a == 1 and copy.inner == inner)
  local deep = table.deepcopy(t)
  check("table.deepcopy", deep ~= t and deep.a == 1 and deep.inner ~= inner and same(deep.inner, {1, 2}))
  local keyed = {x = 1, y = 2, z = 3}
  check("table.keys", same(sorted(table.keys(keyed)), {"x", "y", "z"}) and same(sorted(table.values(keyed)), {1, 2, 3}),
    inspect(table.keys(keyed)))
  check("table.count", table.count({a = 1, b = 2, 7}) == 3 and table.count({}) == 0, table.count({a = 1, b = 2, 7}))
  check("table.find", table.find({"x", "y"}, "y") == 2 and table.find({k = "v"}, "v") == "k"
    and table.find({"x"}, "q") == nil
    and table.contains({"x", "y"}, "x") and not table.contains({"x", "y"}, "q"))
  check("table.map", same(table.map({1, 2, 3}, function(v) return v * 2 end), {2, 4, 6})
    and same(table.filter({1, 2, 3, 4}, function(v) return v % 2 == 0 end), {2, 4}),
    inspect(table.filter({1, 2, 3, 4}, function(v) return v % 2 == 0 end)))
  local list = {1, 2, 3, 4, 5}
  check("table.shuffle", table.shuffle(list) == list and same(sorted(list), {1, 2, 3, 4, 5}), inspect(list))
end)

step("inspect", function()
  local text = inspect({name = "herd", list = {3, 4}})
  check("inspect", type(text) == "string" and text:find("name", 1, true) and text:find("herd", 1, true)
    and text:find("4", 1, true) and inspect(42) == "42" and inspect(nil) == "nil", text)
  local nested = {one = {two = {three = "deepest"}}}
  check("inspect.depth", inspect(nested):find("deepest", 1, true) ~= nil
    and inspect(nested, 1):find("deepest", 1, true) == nil,
    inspect(nested, 1))
end)

step("class", function()
  local Animal = class()
  function Animal:init(name) self.name = name end
  function Animal:speak() return self.name .. " speaks" end
  local Dog = class(Animal)
  function Dog:speak() return self.name .. " barks" end
  local a, d = Animal("ann"), Dog("dan")
  check("class", a.name == "ann" and a:speak() == "ann speaks", a.name)
  check("class.inherit", Dog.super == Animal and d.name == "dan" and d:speak() == "dan barks"
    and Dog.super.speak(d) == "dan speaks", d.name)
end)

step("load", function()
  local chunk = load("return 1 + 1")
  check("load", chunk ~= nil and chunk() == 2)
  local binary, err = load(string.char(27) .. "Lua", "binary", "b")
  check("load.binary", binary == nil and type(err) == "string", err)
  check("collectgarbage", type(collectgarbage("count")) == "number" and collectgarbage("count") > 0)
end)

-- keys: bind and unbind, nothing is pressed
step("keys", function()
  local id = keys.bind("F7", function() end)
  check("keys.bind", math.type(id) == "integer", id)
  check("keys.unbind", events.off(id) == true and events.off(id) == false)
  local withPriority = keys.bind("F8", function() end, 5)
  local withTable = keys.bind("F8", function() end, {priority = 5})
  check("keys.bind.options", math.type(withPriority) == "integer" and math.type(withTable) == "integer"
    and withPriority ~= withTable and events.off(withPriority) and events.off(withTable))
  check("keys.down", keys.down("F7") == false and keys.down("Space") == false)
  local mx, my, left, right, middle = keys.mouse()
  check("keys.mouse", type(mx) == "number" and type(my) == "number" and type(left) == "boolean"
    and type(right) == "boolean" and type(middle) == "boolean", ("%s %s %s"):format(mx, my, left))
  local first = keys.binding("fire")
  check("keys.binding", type(first) == "string" and #first > 0, first)
end)

-- sound: what works in the menu, once the game runs (main.lua's first run comes before the sound system starts)
local function sounds()
  check("sound.play.missing", sound.play("herbivores_no_such_sound.wav") == false)
  check("sound.play", sound.play("conformance_beep.wav", 0.2) == true)  -- the test's own sound, the same in every game
  print("TEST SKIP sound.playAt: needs a hunt (a point of the world)")
  local before = sound.ambience()
  check("sound.ambience", type(before) == "number" and near(sound.ambience(0.5), 0.5) and near(sound.ambience(), 0.5),
    ("%s %s"):format(before, sound.ambience()))
  sound.ambience(nil)
  check("sound.ambience.reset", near(sound.ambience(), before), sound.ambience())
end

-- mods: this mod is installed, on and loaded; its exports reach mods.get
mod.exports = {answer = 42}
local loadedEvent = false
on("mods_loaded", function()
  loadedEvent = true
  step("mods", function()
    local me
    for _, m in ipairs(mods.list()) do
      if m.id == mod.id then me = m end
    end
    check("mods.list", me ~= nil and me.name == mod.name and me.version == mod.version and me.enabled == true
      and me.scripted == true and me.loaded == true and type(me.games) == "table", inspect(me, 1))
    check("mods.list.games", me ~= nil and (function()
      for _, g in ipairs(me.games or {}) do if g == game.id() then return true end end
      return false
    end)(), me and inspect(me.games))
    check("mods.has", mods.has(mod.id) == true and mods.has("herbivores_no_such_mod") == false)
    local exports = mods.get(mod.id)
    check("mods.get", type(exports) == "table" and exports.answer == 42 and mods.get("herbivores_no_such_mod") == nil,
      inspect(exports))
  end)
end)

timer.after(1.5, function()
  step("sound", sounds)
  check("mods_loaded", loadedEvent)
  print("TEST DONE")
end)
