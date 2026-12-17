package helper

import (
	"slices"
	"testing"
)

func TestDNSServersOfTheRealNetwork(t *testing.T) {
	// systemd-resolved lists every link's servers, the tunnel's included.
	resolved := "# comment\nnameserver 172.19.0.1\nnameserver 192.168.1.1\nnameserver 2001:db8::53\nnameserver 192.168.1.1\nsearch lan\n"
	if got, want := resolvConfServers(resolved), []string{"192.168.1.1", "2001:db8::53"}; !slices.Equal(got, want) {
		t.Errorf("resolv.conf = %v, want %v", got, want)
	}
	scutil := `DNS configuration

resolver #1
  nameserver[0] : 172.19.0.1
  order    : 100000

DNS configuration (for scoped queries)

resolver #1
  nameserver[0] : 192.168.64.1
  nameserver[1] : fe80::1%en0
  if_index : 7 (en0)
`
	if got, want := scutilServers(scutil), []string{"192.168.64.1", "fe80::1%en0"}; !slices.Equal(got, want) {
		t.Errorf("scutil = %v, want %v", got, want)
	}
}
