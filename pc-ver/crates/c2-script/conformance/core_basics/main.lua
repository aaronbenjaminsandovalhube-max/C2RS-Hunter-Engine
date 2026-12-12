-- Conformance: the core API that needs no hunt (game info, json, events, mod data, the sandbox, timers).
-- Runs from the main menu. Prints TEST PASS / TEST FAIL per check and TEST DONE at the end.

local function check(name, ok, got)
  if ok then
    print("TEST PASS " .. name)
  else
    print("TEST FAIL " .. name .. ": " .. tostring(got))
  end
end

-- game
check("game.id", type(game.id()) == "string" and #game.id() > 0, game.id())
check("game.apiVersion", math.type(game.apiVersion()) == "integer" and game.apiVersion() >= 1, game.apiVersion())
check("game.version", type(game.version()) == "string" and #game.version() > 0, game.version())
check("game.inHunt.menu", game.inHunt() == false, game.inHunt())

-- json
local original = {a = 1, b = {true, false, "x"}, c = "text"}
local back = json.decode(json.encode(original))
check("json.roundtrip", type(back) == "table" and back.a == 1 and back.b[1] == true and back.b[2] == false
  and back.b[3] == "x" and back.c == "text", json.encode(original))
local bad, err = json.decode("{broken")
check("json.decode.error", bad == nil and type(err) == "string", err)

-- events: custom events, has, emit returning the table after the handlers, off, once
local seen = 0
local id = on("herbivores:ping", function(e)
  seen = seen + 1
  e.answer = (e.value or 0) * 2
end)
check("events.has", events.has("herbivores:ping") == true and events.has("herbivores:nobody") == false)
local e = events.emit("herbivores:ping", {value = 21})
check("events.emit", seen == 1 and e.answer == 42 and e.name == "herbivores:ping", inspect(e))
check("events.off", events.off(id) == true)
events.emit("herbivores:ping", {})
check("events.off.silent", seen == 1, seen)
local once = 0
events.once("herbivores:once", function() once = once + 1 end)
events.emit("herbivores:once")
events.emit("herbivores:once")
check("events.once", once == 1, once)

-- the mod's own data
check("mod.save", mod.save({count = 3, list = {1, 2}}) == true)
local loaded = mod.load()
check("mod.load", type(loaded) == "table" and loaded.count == 3 and loaded.list[2] == 2, inspect(loaded))
check("mod.writeData", mod.writeData("conformance.txt", "hello") == true)
check("mod.readData", mod.readData("conformance.txt") == "hello", mod.readData("conformance.txt"))
check("mod.deleteData", mod.deleteData("conformance.txt") == true and mod.readData("conformance.txt") == nil)
check("mod.read.own", type(mod.read("main.lua")) == "string")

-- the sandbox
check("sandbox.no_io", io == nil, io)
check("sandbox.no_execute", os == nil or os.execute == nil)

-- timers count real seconds: after fires once, every repeats until cancelled
local start = timer.now()
local fired_at, ticks, every
timer.after(0.5, function() fired_at = timer.now() end)
every = timer.every(0.2, function()
  ticks = (ticks or 0) + 1
  if ticks == 3 then timer.cancel(every) end
end)
timer.after(1.5, function()
  check("timer.after", fired_at ~= nil and fired_at - start >= 0.45, fired_at and fired_at - start)
  check("timer.every.cancel", ticks == 3, ticks)
  print("TEST DONE")
end)
