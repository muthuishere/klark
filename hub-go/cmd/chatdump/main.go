// chatdump turns the output of "klark transcript --pane P --json" into the JSON the hub serves for GET .../chat
// ({rows, rev, agent, status, source, reader, ...}), using the hub's own feed code. Used by hub-go/ui/scripts/real-dump.sh.
//
//	chatdump [-machine real] [-pane p1] [file]   (stdin when no file)
package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"os"

	"github.com/muthuishere/klark/hub-go/internal/hub"
)

func main() {
	machine := flag.String("machine", "real", "machine id (used for file links)")
	pane := flag.String("pane", "p1", "pane id (used for file links)")
	flag.Parse()
	in := io.Reader(os.Stdin)
	if flag.NArg() > 0 {
		f, err := os.Open(flag.Arg(0))
		if err != nil {
			fmt.Fprintln(os.Stderr, "chatdump:", err)
			os.Exit(1)
		}
		defer f.Close()
		in = f
	}
	raw, err := io.ReadAll(in)
	if err != nil {
		fmt.Fprintln(os.Stderr, "chatdump:", err)
		os.Exit(1)
	}
	if err := json.NewEncoder(os.Stdout).Encode(hub.ChatFromTranscript(*machine, *pane, raw)); err != nil {
		fmt.Fprintln(os.Stderr, "chatdump:", err)
		os.Exit(1)
	}
}
