-- Sortiescope events: kills, takeoffs, landings, crashes. Lives in Saved Games\DCS\Scripts\Hooks.
-- Export.lua cannot see these; onGameEvent is documented in API\Sim_ControlAPI.md.

local PORT = 42674
local udp, seq, session = nil, 0, "hook"
local cb = {}

local function text(v) return (tostring(v == nil and "" or v):gsub("[%c]", " ")) end

local function send(...)
  if not udp then return end
  local v = { ... }
  for i = 1, select("#", ...) do v[i] = text(v[i]) end -- not #v: an argument can be nil
  seq = seq + 1
  udp:send("S1\t" .. session .. "\t" .. seq .. "\nT\t" .. text(DCS.getModelTime()) .. "\n" .. table.concat(v, "\t"))
end

local function player(id)
  local ok, name = pcall(net.get_player_info, id, "name")
  return ok and name or ""
end

function cb.onSimulationStart()
  pcall(function()
    package.path = package.path .. ";" .. lfs.currentdir() .. "/LuaSocket/?.lua"
    package.cpath = package.cpath .. ";" .. lfs.currentdir() .. "/LuaSocket/?.dll"
    udp = require("socket").udp()
    udp:settimeout(0)
    udp:setpeername("127.0.0.1", PORT)
    send("M", "mission", DCS.getMissionName())
  end)
end

-- Argument order per event is the one listed in DCS_ControlAPI.md. No return value: these
-- callbacks run for every script and a return could stop the others.
function cb.onGameEvent(name, a, b, c, d, e, f, g)
  local ok, err = pcall(function()
    if name == "kill" then
      send("E", "kill", player(a), b, c, player(d), e, f, g)
    elseif name == "takeoff" or name == "landing" then
      send("E", name, player(a), b, c)
    elseif name == "crash" or name == "eject" or name == "pilot_death" then
      send("E", name, player(a), b)
    elseif name == "self_kill" then
      send("E", name, player(a))
    else
      send("E", "other", name) -- only the name: the rest can be chat or other players
    end
  end)
  if not ok then
    pcall(send, "W", err)
    pcall(log.write, "SORTIESCOPE", log.ERROR, tostring(err))
  end
end

function cb.onSimulationStop()
  pcall(function() udp:close() end)
  udp = nil
end

DCS.setUserCallbacks(cb)
