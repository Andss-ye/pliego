-- pliego en Rex: «Pliego: open board» en la paleta abre un tablero a la derecha del
-- panel actual. La tecla @ del tablero escribe en ese panel, donde suele estar el agente.

local M = {}

local SHELL = "com.superlogical.terminal.shell"
local TERMINAL = "com.superlogical.terminal"

-- Carpeta del programa que está al frente del panel, o la última que informó su shell.
local function cwd(ctx)
  if ctx.block_id == nil then return nil end
  local info = rex.block.call(TERMINAL, "process", { block_id = ctx.block_id })
  if type(info) == "table" and type(info.foreground) == "table"
    and type(info.foreground.cwd) == "string" and info.foreground.cwd ~= "" then
    return info.foreground.cwd
  end
  local pwd = rex.block.call(TERMINAL, "pwd", { block_id = ctx.block_id })
  if type(pwd) ~= "table" or type(pwd.pwd) ~= "string" then return nil end
  local path = pwd.pwd:match("^file://[^/]*(/.*)$")
  if path == nil then return nil end
  return (path:gsub("%%(%x%x)", function(hex) return string.char(tonumber(hex, 16)) end))
end

local function exists(path)
  local file = io.open(path)
  if file then file:close() end
  return file ~= nil
end

-- `board.pliego`, o el `tablero.pliego` que creaban las versiones hasta la 0.1.2.
local function default_board(dir)
  if not exists(dir .. "/board.pliego") and exists(dir .. "/tablero.pliego") then
    return "tablero.pliego"
  end
  return "board.pliego"
end

function M.setup(opts)
  local bin = (opts and opts.bin) or "pliego"

  rex.action{
    name = "pliego_open",
    title = "Pliego: open board",
    description = "Opens board.pliego from this folder on the right (creates it if missing)."
      .. " On the board, @ asks the agent in this pane for a drawing.",
    category = "Pliego",
    keywords = "pliego tablero pizarra whiteboard board diagrama dibujo draw excalidraw tldraw wireframe",
    args = { path = "string?" },
    run = function(ctx, args)
      local dir = cwd(ctx) or os.getenv("HOME") or "/"
      local path = (args and args.path) or default_board(dir)
      if path:sub(1, 1) ~= "/" then path = dir .. "/" .. path end
      local command = { bin, path }
      if ctx.block_id ~= nil then
        command[#command + 1] = "--agent"
        command[#command + 1] = "rex:" .. ctx.block_id
      end
      local layout = { block = { flavor = SHELL, label = "pliego", options = { command = command, cwd = dir } } }
      local err
      if ctx.block_id == nil then
        _, err = rex.session.new_window{ label = "pliego", layout = layout, focus = true }
      else
        _, err = rex.session.new_split{
          anchor_id = ctx.block_id,
          direction = "horizontal",
          side = "after",
          focus = true,
          layout = layout,
        }
      end
      if err ~= nil then error("pliego: could not open the pane: " .. tostring(err), 0) end
    end,
  }
end

return M
