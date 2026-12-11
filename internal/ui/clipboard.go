package ui

import (
	"fmt"
	"os"
	"os/exec"
	"runtime"
	"strings"
)

// copyToClipboard copies text to the system clipboard across Linux, macOS, and Windows.
func copyToClipboard(text string) error {
	switch runtime.GOOS {
	case "windows":
		cmd := exec.Command("clip")
		cmd.Stdin = strings.NewReader(text)
		return cmd.Run()
	case "darwin":
		cmd := exec.Command("pbcopy")
		cmd.Stdin = strings.NewReader(text)
		return cmd.Run()
	default:
		type clipTool struct {
			name string
			args []string
		}
		var tools []clipTool
		if os.Getenv("WAYLAND_DISPLAY") != "" {
			tools = append(tools, clipTool{"wl-copy", nil})
		}
		tools = append(tools,
			clipTool{"xclip", []string{"-selection", "clipboard"}},
			clipTool{"xsel", []string{"--clipboard", "--input"}},
			clipTool{"wl-copy", nil},
		)
		for _, tool := range tools {
			if _, err := exec.LookPath(tool.name); err == nil {
				cmd := exec.Command(tool.name, tool.args...)
				cmd.Stdin = strings.NewReader(text)
				if err := cmd.Run(); err == nil {
					return nil
				}
			}
		}
		return fmt.Errorf("no clipboard tool found (install xclip, xsel, or wl-clipboard)")
	}
}

func defaultDirectoryPlaceholder() string {
	if runtime.GOOS == "windows" {
		return `C:\Users\you\Recordings`
	}
	return "~/Recordings"
}
