package app

import (
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

// A get_tree whose answer is lost is sent again even when somebody is always waiting, and a machine that
// stops answering keeps the tree it sent last.
func TestTreeSurvivesLostAnswers(t *testing.T) {
	a, ts := newApp(t, nil)
	a.Runtime.TreeFresh, a.Runtime.TreeWait = time.Millisecond, 400*time.Millisecond
	var deaf atomic.Bool
	deaf.Store(true)
	answer := machineBehaviour("rev1")
	fm := connect(t, ts.URL, machineToken, "", 5, func(m *fakeMachine, msg map[string]any) {
		if msg["type"] == "get_tree" && deaf.Load() {
			return
		}
		answer(m, msg)
	})
	defer fm.stop()
	c := newClient(t, ts.URL)
	c.login("admin", "adminadmin")

	stop := make(chan struct{})
	var wg sync.WaitGroup
	for i := 0; i < 4; i++ { // staggered, so there is a waiter at every moment
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			time.Sleep(time.Duration(i) * 100 * time.Millisecond)
			for {
				select {
				case <-stop:
					return
				default:
					c.do("GET", "/api/machines/mac/tree", nil)
				}
			}
		}(i)
	}
	waitFor(t, "the first request", func() bool { return fm.count("get_tree") > 0 })
	time.Sleep(200 * time.Millisecond)
	deaf.Store(false)
	waitFor(t, "a second request", func() bool { return fm.count("get_tree") > 1 })
	close(stop)
	wg.Wait()
	if r, b := c.do("GET", "/api/machines/mac/tree", nil); r.StatusCode != 200 || !strings.Contains(string(b), "p1") {
		t.Fatalf("tree %d %s", r.StatusCode, b)
	}

	deaf.Store(true)
	time.Sleep(20 * time.Millisecond)
	if r, b := c.do("GET", "/api/machines/mac/tree", nil); r.StatusCode != 200 || !strings.Contains(string(b), "p1") {
		t.Fatalf("a slow machine lost its tree: %d %s", r.StatusCode, b)
	}
}
