package provider

import (
	"context"
	"fmt"
	"os"
	"testing"
	"time"

	"github.com/hashicorp/terraform-plugin-framework/providerserver"
	"github.com/hashicorp/terraform-plugin-go/tfprotov6"
	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

// The acceptance tests run against a live bizkit with TF_ACC=1 and
// BIZKIT_ENDPOINT, BIZKIT_TOKEN, BIZKIT_WORKSPACE_ID and BIZKIT_PROJECT_ID
// set; scripts/test-tofu.sh starts a server, seeds a workspace and sets
// them. BIZKIT_PROJECT_ID is a project the tests share, because an API
// token can't delete projects.
var protoV6ProviderFactories = map[string]func() (tfprotov6.ProviderServer, error){
	"bizkit": providerserver.NewProtocol6WithError(New("test")()),
}

func testAccPreCheck(t *testing.T) {
	t.Helper()
	for _, env := range []string{"BIZKIT_ENDPOINT", "BIZKIT_TOKEN", "BIZKIT_WORKSPACE_ID", "BIZKIT_PROJECT_ID"} {
		if os.Getenv(env) == "" {
			t.Fatalf("%s must be set for acceptance tests; run scripts/test-tofu.sh", env)
		}
	}
}

// accClient is a client for changing things behind the provider's back.
func accClient(t *testing.T) (c *client.Client, workspace, project string) {
	t.Helper()
	if os.Getenv("TF_ACC") == "" {
		t.Skip("acceptance tests need TF_ACC=1; run mise run test:tofu")
	}
	c, err := client.New(os.Getenv("BIZKIT_ENDPOINT"), os.Getenv("BIZKIT_TOKEN"), "", nil)
	if err != nil {
		t.Fatal(err)
	}
	return c, os.Getenv("BIZKIT_WORKSPACE_ID"), os.Getenv("BIZKIT_PROJECT_ID")
}

// uniq gives a name-safe suffix so test runs never collide.
func uniq() string { return fmt.Sprintf("%x", time.Now().UnixNano())[6:] }

// sharedProject is the Terraform reference to the project the tests share.
func sharedProject() string { return fmt.Sprintf("%q", os.Getenv("BIZKIT_PROJECT_ID")) }

var bg = context.Background()

// importByProject builds the import ID of a child resource, which is
// `<project_id>/<id>`.
func importByProject(address string) resource.ImportStateIdFunc {
	return func(s *terraform.State) (string, error) {
		attrs := s.RootModule().Resources[address].Primary.Attributes
		return attrs["project_id"] + "/" + attrs["id"], nil
	}
}
