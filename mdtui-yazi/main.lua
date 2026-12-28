--- mdtui.yazi: Rich Markdown previewer plugin for Yazi powered by `mdtui --preview`.
--- Falls back cleanly to Yazi's built-in `code` previewer if `mdtui` is unavailable.
--- Also renders the first local image referenced in the Markdown file via `ya.image_show()`.

local M = {}

local state = {
	theme = nil,
}

--- Optional configuration from `~/.config/yazi/init.lua`:
---   require("mdtui"):setup({ theme = "tokyo-night" })
function M:setup(opts)
	opts = opts or {}
	state.theme = opts.theme
end

--- Find the first local image referenced in a Markdown file (`![alt](path)`).
local function find_first_local_image(file_path)
	local f = io.open(file_path, "r")
	if not f then
		return nil
	end
	local content = f:read(65536) -- Scan first 64 KB for fast preview response
	f:close()
	if not content then
		return nil
	end

	local base_dir = file_path:match("^(.*)/[^/]+$") or "."
	for raw_url in content:gmatch("!%b[](([^)%s]+))") do
		local url = raw_url:gsub("#.*$", "")
		if
			not url:match("^https?://")
			and not url:match("^data:")
			and not url:match("^mailto:")
		then
			local resolved = url:sub(1, 1) == "/" and url or (base_dir .. "/" .. url)
			local test = io.open(resolved, "rb")
			if test then
				test:close()
				return Url(resolved)
			end
		end
	end
	return nil
end

function M:peek(job)
	local file_path = tostring(job.file.url)
	local img_url = find_first_local_image(file_path)

	-- Split preview area if a local image is present (top: Markdown text, bottom: image).
	local text_area = job.area
	local img_area = nil
	if img_url and job.area.h >= 12 then
		local img_h = math.max(5, math.floor(job.area.h * 0.38))
		local text_h = job.area.h - img_h
		text_area = ui.Rect { x = job.area.x, y = job.area.y, w = job.area.w, h = text_h }
		img_area = ui.Rect { x = job.area.x, y = job.area.y + text_h, w = job.area.w, h = img_h }
	end

	local cmd = Command("mdtui")
		:arg("--preview")
		:arg(file_path)
		:arg("--width")
		:arg(tostring(text_area.w))
		:arg("--height")
		:arg(tostring(text_area.h))
		:arg("--scroll")
		:arg(tostring(job.skip))

	if state.theme then
		cmd = cmd:arg("--theme"):arg(state.theme)
	end

	local child, err = cmd:stdout(Command.PIPED):stderr(Command.NULL):spawn()
	if not child then
		-- Fallback cleanly to Yazi's built-in code previewer when `mdtui` isn't installed.
		return require("code"):peek(job)
	end

	local output, wait_err = child:wait_with_output()
	if not output or wait_err or not output.status.success then
		return require("code"):peek(job)
	end

	local lines = ui.Text.parse(output.stdout)
	ya.preview_widget(job, lines:area(text_area))

	if img_url and img_area then
		ya.image_show(img_url, img_area)
	end
end

function M:seek(job)
	local h = cx.tab.current.hovered
	if not h or h.url ~= job.file.url then
		return
	end

	local step = math.floor(job.units * job.area.h / 10)
	step = step == 0 and ya.clamp(-1, job.units, 1) or step

	ya.emit("peek", {
		math.max(0, cx.tab.preview.skip + step),
		only_if = job.file.url,
		scope = job.scope,
	})
end

function M:spot(job)
	require("file"):spot(job)
end

return M
