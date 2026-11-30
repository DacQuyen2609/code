;(() => {
	try {
		const theme = window.localStorage.getItem('modrinth-ui-theme')
		document.documentElement.dataset.uiTheme = theme === 'liquid-glass' ? 'liquid-glass' : 'default'
	} catch {
		document.documentElement.dataset.uiTheme = 'default'
	}

	try {
		const rawWallpaper = window.localStorage.getItem('modrinth-lively-wallpaper')
		const parsed = rawWallpaper ? JSON.parse(rawWallpaper) : null
		const valid =
			Boolean(parsed) &&
			typeof parsed.filePath === 'string' &&
			parsed.filePath.trim().length > 0 &&
			(parsed.kind === 'image' || parsed.kind === 'video')
		document.documentElement.dataset.hasWallpaper = valid ? 'true' : 'false'
	} catch {
		document.documentElement.dataset.hasWallpaper = 'false'
	}
})()
