package main

// Windows DNS goes through the TUN by its own settings and the WFP "dns" filter.
func resolvedManagesDNS() bool { return false }

// UAC is always there on Windows.
func pkexecAvailable() bool { return true }
