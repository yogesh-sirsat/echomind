package cmd

import (
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"

	"echomind/internal/ui"

	"github.com/spf13/cobra"
)

var installCmd = &cobra.Command{
	Use:   "install",
	Short: "Install EchoMind to your PATH and create the 'em' shorthand",
	Run: func(cmd *cobra.Command, args []string) {
		exePath, err := os.Executable()
		if err != nil {
			fmt.Printf("Error getting executable path: %v\n", err)
			return
		}
		exePath, err = filepath.EvalSymlinks(exePath)
		if err != nil {
			fmt.Printf("Error resolving executable path: %v\n", err)
			return
		}

		if runtime.GOOS == "windows" {
			installWindows(exePath)
			return
		}
		installUnix(exePath)
	},
}

func installWindows(exePath string) {
	exeDir := filepath.Dir(exePath)

	// PowerShell command to add to user PATH if not already there
	psCmd := fmt.Sprintf(`
		$newPath = "%s"
		$oldPath = [Environment]::GetEnvironmentVariable("Path", "User")
		if ($oldPath -notlike "*$newPath*") {
			[Environment]::SetEnvironmentVariable("Path", "$oldPath;$newPath", "User")
			Write-Output "Successfully added to PATH."
		} else {
			Write-Output "Already in PATH."
		}
	`, exeDir)

	out, err := exec.Command("powershell", "-Command", psCmd).CombinedOutput()
	if err != nil {
		fmt.Printf("Error updating PATH: %v\n%s\n", err, string(out))
		return
	}

	// Create em.bat shorthand in the same directory
	batPath := filepath.Join(exeDir, "em.bat")
	batContent := fmt.Sprintf("@echo off\n\"%s\" %%*", exePath)
	err = os.WriteFile(batPath, []byte(batContent), 0644)
	if err != nil {
		fmt.Printf("Error creating shorthand: %v\n", err)
	} else {
		fmt.Println(ui.InfoStyle.Render("Shorthand 'em' created successfully."))
	}

	fmt.Println(ui.InfoStyle.Render(string(out)))
	fmt.Println(ui.StatusStyle.Render("You may need to restart your terminal for changes to take effect."))
}

func installUnix(exePath string) {
	home, err := os.UserHomeDir()
	if err != nil {
		fmt.Printf("Error finding home directory: %v\n", err)
		return
	}

	binDir := filepath.Join(home, ".local", "bin")
	if err := os.MkdirAll(binDir, 0755); err != nil {
		fmt.Printf("Error creating %s: %v\n", binDir, err)
		return
	}

	targetBin := filepath.Join(binDir, "echomind")
	if exePath != targetBin {
		if err := copyExecutable(exePath, targetBin); err != nil {
			fmt.Printf("Error installing binary to %s: %v\n", targetBin, err)
			return
		}
	}
	fmt.Println(ui.InfoStyle.Render(fmt.Sprintf("Installed echomind to %s", targetBin)))

	shorthandPath := filepath.Join(binDir, "em")
	_ = os.Remove(shorthandPath)
	if err := os.Symlink(targetBin, shorthandPath); err != nil {
		fmt.Printf("Error creating 'em' symlink: %v\n", err)
	} else {
		fmt.Println(ui.InfoStyle.Render(fmt.Sprintf("Shorthand 'em' linked at %s", shorthandPath)))
	}

	// Ensure ~/.local/bin is on PATH
	pathEnv := os.Getenv("PATH")
	if !pathContains(pathEnv, binDir) {
		rcUpdated := ensureLocalBinInShellRC(home)
		if rcUpdated != "" {
			fmt.Println(ui.InfoStyle.Render(fmt.Sprintf("Added %s to PATH in %s", binDir, rcUpdated)))
			fmt.Println(ui.StatusStyle.Render("Run 'source " + rcUpdated + "' or open a new terminal to use 'echomind' and 'em'."))
		} else {
			fmt.Println(ui.StatusStyle.Render(fmt.Sprintf("Add %s to your PATH to run 'echomind' and 'em' from anywhere.", binDir)))
		}
	} else {
		fmt.Println(ui.InfoStyle.Render("~/.local/bin is already in your PATH. You can run 'echomind' or 'em' anywhere!"))
	}
}

func copyExecutable(src, dst string) error {
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()

	tmp := dst + ".tmp"
	out, err := os.OpenFile(tmp, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, 0755)
	if err != nil {
		return err
	}

	if _, err := io.Copy(out, in); err != nil {
		out.Close()
		_ = os.Remove(tmp)
		return err
	}
	if err := out.Close(); err != nil {
		_ = os.Remove(tmp)
		return err
	}

	return os.Rename(tmp, dst)
}

func pathContains(pathEnv, dir string) bool {
	for _, p := range filepath.SplitList(pathEnv) {
		if filepath.Clean(p) == filepath.Clean(dir) {
			return true
		}
	}
	return false
}

func ensureLocalBinInShellRC(home string) string {
	shell := filepath.Base(os.Getenv("SHELL"))
	rcName := ".bashrc"
	if shell == "zsh" {
		rcName = ".zshrc"
	}
	rcPath := filepath.Join(home, rcName)

	existing, err := os.ReadFile(rcPath)
	if err == nil && strings.Contains(string(existing), ".local/bin") {
		return ""
	}

	line := "\n# Added by EchoMind\nexport PATH=\"$HOME/.local/bin:$PATH\"\n"
	f, err := os.OpenFile(rcPath, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0644)
	if err != nil {
		return ""
	}
	defer f.Close()

	if _, err := f.WriteString(line); err != nil {
		return ""
	}
	return rcPath
}

func init() {
	rootCmd.AddCommand(installCmd)
}
