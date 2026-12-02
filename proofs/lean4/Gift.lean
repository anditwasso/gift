-- SPDX-License-Identifier: Apache-2.0
-- Umbrella root module for the Gift formal verification suite (85 checked leaf Gift.* modules: 71 repo-fused + 11 Clean Spec v1.0 Gift.V1.* + 3 L2/L2.5 Wire/IR/TCB Refinement Gift.Refinement.*).
import Gift.Core
import Gift.Frontend
import Gift.Semantics
import Gift.Distributed
import Gift.Security
import Gift.Wall2
import Gift.Integration
import Gift.Security.Gift69_CapabilityAndTimeTravel
import Gift.V1
import Gift.Refinement.BackendBisimulation
import Gift.Refinement.Gfc3L3Refinement
import Gift.Refinement.Gfc3WireRefinement
import Gift.Refinement.TcbRustEquivalence
