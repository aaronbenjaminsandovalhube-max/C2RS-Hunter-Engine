-- Conformance: the weather (the weather table, world.weather and world.wind).
-- The harness starts a hunt on the first map. Prints TEST PASS / TEST FAIL per check and TEST DONE at the end.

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

local function isColor(c)
  if type(c) ~= "table" then return false end
  for _, k in ipairs({"r", "g", "b"}) do
    if type(c[k]) ~= "number" or c[k] < 0 or c[k] > 1 then return false end
  end
  return true
end

-- the values of weather.current() a check prints when it fails
local function show(c)
  if type(c) ~= "table" then return tostring(c) end
  return ("preset %s fade %s rain %s snow %s lightning %s cover %s fogStart %s fogEnd %s"):format(
    tostring(c.preset), tostring(c.fade), tostring(c.rain), tostring(c.snow), tostring(c.lightning),
    tostring(c.cover), tostring(c.fogStart), tostring(c.fogEnd))
end

-- runs one step; an error in it is a failed check, and the test goes on
local function step(name, fn)
  local ok, err = pcall(fn)
  if not ok then check(name, false, "error " .. tostring(err)) end
end

-- outside a hunt (main.lua runs in the main menu)
local all = true
for _, p in ipairs({"map", "clear", "overcast", "fog", "rain", "storm", "snow", "blizzard"}) do
  if not has(weather.presets(), p) then all = false end
end
check("weather.presets", all, inspect(weather.presets()))
check("weather.current.menu", weather.current() == nil, show(weather.current()))
check("weather.set.menu", pcall(weather.set, "rain") == false)

local map -- weather.current() at the start of the hunt

local function start()
  step("weather.current", function()
    map = weather.current()
    check("weather.current", type(map) == "table" and map.preset == "map" and map.fade == 0 and map.rain == 0
      and map.lightning == 0 and map.cover == 0, show(map))
    local ok = type(map.fogStart) == "number" and type(map.fogEnd) == "number" and type(map.cloudsSpeed) == "number"
      and type(map.snow) == "number" and isColor(map.skyColor) and isColor(map.sunColor)
      and isColor(map.shadowColor) and isColor(map.skyPlaneColor) and type(map.target) == "table"
    check("weather.current.fields", ok, inspect(map))
  end)

  step("world.weather", function()
    local w = world.weather
    check("world.weather.fog", near(w.fogStart, map.fogStart, 0.01) and near(w.fogEnd, map.fogEnd, 0.01)
      and w.fogEnd > w.fogStart, ("%s %s"):format(w.fogStart, w.fogEnd))
    check("world.weather.colors", isColor(w.skyColor) and isColor(w.sunColor) and isColor(w.shadowColor)
      and near(w.skyColor.r, map.skyColor.r, 1e-4), inspect(w.skyColor))
    check("world.weather.time", has({"dawn", "day", "night"}, w.time) and w.time == world.time(),
      ("%s %s"):format(w.time, world.time()))
    check("world.weather.snow", near(w.snow, weather.snow(), 0.001), ("%s %s"):format(w.snow, weather.snow()))
    check("world.weather.viewDistance", type(w.viewDistance) == "number" and w.viewDistance >= 512
      and w.viewDistance <= 58368, w.viewDistance)
    check("world.weather.counts", math.type(w.fogCount) == "integer" and w.fogCount >= 0
      and math.type(w.waterCount) == "integer" and w.waterCount >= 0, ("%s %s"):format(w.fogCount, w.waterCount))
    if w.fogCount >= 1 then
      local height, poisonous = w:fog(1)
      check("world.weather.fogVolume", type(height) == "number" and type(poisonous) == "boolean",
        ("%s %s"):format(height, poisonous))
    else
      print("TEST SKIP world.weather.fogVolume: the map has no fog volumes")
    end
    if w.waterCount >= 1 then
      local water = w:water(1)
      check("world.weather.water", type(water) == "table" and type(water.level) == "number"
        and type(water.opacity) == "number" and isColor(water.color), inspect(water))
    else
      print("TEST SKIP world.weather.water: the map has no water")
    end
  end)

  -- one value at a time: at once, read back, then nil for the map's own
  step("weather.values", function()
    local r = weather.rain(0.5)
    check("weather.rain", near(r, 0.5) and near(weather.rain(), 0.5),
      ("returned %s, reads %s"):format(r, weather.rain()))
    local c = weather.cover(0.4)
    check("weather.cover", near(c, 0.4) and near(weather.cover(), 0.4),
      ("returned %s, reads %s"):format(c, weather.cover()))
    local l = weather.lightning(2)
    check("weather.lightning", near(l, 2) and near(weather.lightning(), 2),
      ("returned %s, reads %s"):format(l, weather.lightning()))
    local s = weather.snow(0.3)
    check("weather.snow", near(s, 0.3) and near(weather.snow(), 0.3) and near(world.weather.snow, 0.3),
      ("returned %s, reads %s, world.weather.snow %s"):format(s, weather.snow(), world.weather.snow))
    weather.rain(nil)
    weather.cover(nil)
    weather.lightning(nil)
    weather.snow(nil)
    check("weather.values.nil", weather.rain() == 0 and weather.cover() == 0 and weather.lightning() == 0
      and near(weather.snow(), map.snow), show(weather.current()))
    -- a fade over 2 seconds
    weather.rain(1, 2)
    local now = weather.current()
    check("weather.rain.fade.target", near(now.target.rain, 1) and now.rain < 1, show(now))
  end)
end

local function fading()
  step("weather.rain.fade.middle", function()
    local r = weather.rain()
    check("weather.rain.fade.middle", r > 0 and r < 1, r)
  end)
end

local function presets()
  step("weather.rain.fade.end", function()
    check("weather.rain.fade.end", near(weather.rain(), 1), weather.rain())
  end)

  step("weather.set.presets", function()
    weather.set("rain")
    local c = weather.current()
    check("weather.set.rain", c.preset == "rain" and near(c.rain, 0.7) and c.lightning == 0 and c.fade == 0, show(c))
    weather.set("storm")
    c = weather.current()
    check("weather.set.storm", c.preset == "storm" and c.rain > 0 and near(c.lightning, 6), show(c))
    weather.set("fog")
    c = weather.current()
    check("weather.set.fog", c.preset == "fog" and near(c.fogStart, 0, 0.01) and c.fogEnd < map.fogEnd, show(c))
    weather.set("snow")
    c = weather.current()
    check("weather.set.snow", c.preset == "snow" and c.snow >= 0.6 - 1e-6 and c.rain == 0, show(c))
    weather.set("clear")
    c = weather.current()
    check("weather.set.clear", c.preset == "clear" and c.rain == 0 and c.snow == 0 and c.lightning == 0, show(c))
    check("weather.set.unknown", pcall(weather.set, "herbivores_no_such_preset") == false)
  end)

  step("weather.set.table", function()
    weather.set({preset = "rain", rain = 0.4, skyColor = "#405060", sunColor = {r = 1, g = 0.5, b = 0}})
    local c = weather.current()
    check("weather.set.table", c.preset == "custom" and near(c.rain, 0.4) and near(c.skyColor.r, 0x40 / 255, 0.002)
      and near(c.skyColor.b, 0x60 / 255, 0.002) and near(c.sunColor.g, 0.5, 0.002),
      show(c) .. " " .. inspect(c.skyColor))
    weather.set({lightning = 3})
    c = weather.current()
    check("weather.set.table.partial", near(c.lightning, 3) and near(c.rain, 0.4), show(c))
  end)

  step("weather.set.fade", function()
    weather.set("clear", 2)
    local c = weather.current()
    check("weather.set.fade", c.preset == "clear" and near(c.fade, 2, 0.05) and c.target.rain == 0
      and c.target.lightning == 0, show(c))
  end)
end

local function finish()
  step("weather.set.fade.end", function()
    local c = weather.current()
    check("weather.set.fade.end", c.fade == 0 and c.rain == 0 and c.lightning == 0, show(c))
  end)

  step("weather.reset", function()
    weather.set("storm")
    weather.reset()
    local c = weather.current()
    check("weather.reset", c.preset == "map" and c.rain == 0 and c.lightning == 0 and c.cover == 0
      and near(c.fogEnd, map.fogEnd, 0.01) and near(c.skyColor.r, map.skyColor.r, 1e-4), show(c))
  end)

  step("world.weather.write", function()
    local w = world.weather
    w.fogEnd = map.fogEnd * 0.5
    check("world.weather.write", near(w.fogEnd, map.fogEnd * 0.5, 0.01)
      and near(weather.current().fogEnd, map.fogEnd * 0.5, 0.01), ("%s %s"):format(w.fogEnd, weather.current().fogEnd))
    weather.rain(0.5)
    w:reset()
    local c = weather.current()
    check("world.weather.reset", near(w.fogEnd, map.fogEnd, 0.01) and c.preset == "map" and c.rain == 0, show(c))
  end)

  step("weather.strike", function()
    -- toward the middle of the map, 40000 units (about 310 m) away
    local x, _, z = player.pos()
    local sx = x < 131072 and x + 40000 or x - 40000
    local s = weather.strike(sx, z)
    check("weather.strike", type(s) == "table" and near(s.x, sx, 1) and near(s.z, z, 1) and near(s.distance, 40000, 50)
      and near(s.delay, s.distance / 128 / 343, 0.01), inspect(s))
  end)

  step("world.wind", function()
    local wind = world.wind
    check("world.wind.read", type(wind.yaw) == "number" and type(wind.speed) == "number" and wind.speed >= 0
      and wind.speed <= 100 and type(wind.locked) == "boolean" and type(wind.targetYaw) == "number"
      and type(wind.targetSpeed) == "number" and near(wind.dirX ^ 2 + wind.dirZ ^ 2, 1, 0.01),
      ("yaw %s speed %s locked %s dir %s %s"):format(wind.yaw, wind.speed, wind.locked, wind.dirX, wind.dirZ))
    wind.locked = true
    wind.yaw = 90
    wind.speed = 10
    check("world.wind.write", wind.locked == true and near(wind.yaw, 90, 0.01) and near(wind.speed, 10, 0.01),
      ("yaw %s speed %s locked %s"):format(wind.yaw, wind.speed, wind.locked))
  end)

  timer.after(1, function()
    step("world.wind.locked", function()
      local wind = world.wind
      local fx, fz = math.forward(90)
      check("world.wind.locked", near(wind.yaw, 90, 0.01) and near(wind.speed, 10, 0.01)
        and near(wind.dirX, fx, 0.01) and near(wind.dirZ, fz, 0.01),
        ("yaw %s speed %s dir %s %s"):format(wind.yaw, wind.speed, wind.dirX, wind.dirZ))
      wind.locked = false
    end)
    print("TEST DONE")
  end)
end

on("hunt_start", function()
  timer.after(1, start)
  timer.after(2, fading)
  timer.after(3.4, presets)
  timer.after(6, finish)
end)
