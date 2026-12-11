// Command bb is BuildBuddy's CLI cut down to Remote Bazel: `bb remote` runs one Bazel command on a
// BuildBuddy remote runner and never starts or downloads Bazel on this machine.
package main

import (
	"fmt"
	"os"
	"strings"

	"github.com/buildbuddy-io/buildbuddy/cli/log"
	"github.com/buildbuddy-io/buildbuddy/cli/remotebazel"
)

const usage = "usage: bb [--verbose=1] remote [remote flags] <bazel command> [bazel arguments]"

func main() {
	arguments := os.Args[1:]
	if len(arguments) > 0 && strings.HasPrefix(arguments[0], "--verbose=") {
		log.Configure(strings.TrimPrefix(arguments[0], "--verbose="))
		arguments = arguments[1:]
	}
	if len(arguments) == 0 || arguments[0] != "remote" {
		fmt.Fprintln(os.Stderr, usage)
		os.Exit(2)
	}
	exitCode, err := remotebazel.HandleRemoteBazel(arguments[1:])
	if err != nil {
		fmt.Fprintf(os.Stderr, "bb: %s\n", err)
		if exitCode == 0 {
			exitCode = 1
		}
	}
	os.Exit(exitCode)
}
