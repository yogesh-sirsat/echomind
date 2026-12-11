package ui

import (
	"fmt"
	"io"
	"os"
	"os/exec"
	"runtime"
	"strings"

	"github.com/aymanbagabas/go-osc52/v2"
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

		// Fall back to OSC 52 terminal clipboard escape sequence (supported by Ghostty,
		// Kitty, Alacritty, WezTerm, VS Code, iTerm2, Windows Terminal, etc.).
		if err := writeOSC52Clipboard(text); err == nil {
			return nil
		}

		return fmt.Errorf("no clipboard tool found (install xclip, xsel, or wl-clipboard)")
	}
}

func writeOSC52Clipboard(text string) error {
	tty, err := os.OpenFile("/dev/tty", os.O_WRONLY, 0)
	if err != nil {
		return err
	}
	defer tty.Close()
	return writeOSC52To(tty, text)
}

func writeOSC52To(w io.Writer, text string) error {
	seq := osc52.New(text)
	if os.Getenv("TMUX") != "" {
		seq = seq.Tmux()
	} else if os.Getenv("STY") != "" {
		seq = seq.Screen()
	}
	_, err := seq.WriteTo(w)
	return err
}

func defaultDirectoryPlaceholder() string {
	if runtime.GOOS == "windows" {
		return `C:\Users\you\Recordings`
	}
	return "~/Recordings"
}
