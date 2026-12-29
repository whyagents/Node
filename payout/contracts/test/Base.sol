// SPDX-License-Identifier: MIT
pragma solidity 0.8.34;

import {WhyPayouts} from "../src/WhyPayouts.sol";
import {WhyToken} from "../src/WhyToken.sol";

/// The few test commands used here, so the tests need no extra package.
interface Vm {
    function prank(address) external;
    function startPrank(address) external;
    function stopPrank() external;
    function warp(uint256) external;
    function chainId(uint256) external;
    function expectRevert() external;
    function expectRevert(bytes4) external;
    function expectRevert(bytes calldata) external;
    function expectEmit(bool, bool, bool, bool, address) external;
    function assume(bool) external pure;
}

struct Line {
    address account;
    uint256 total;
}

abstract contract Base {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    address internal constant OWNER = address(0x0A11CE);
    address internal constant POSTER = address(0x705735);
    address internal constant GUARDIAN = address(0x60A4D);
    address internal constant STRANGER = address(0x5772A);
    address internal constant ANN = address(0xA1);
    address internal constant BEN = address(0xB2);
    address internal constant CAT = address(0xC3);

    uint256 internal constant T0 = 1_800_000_000;
    uint256 internal constant MAX = 1_000 ether;
    uint256 internal constant SUPPLY = 1_000_000 ether;
    uint256 internal constant WAIT = 6 days;

    WhyToken internal token;
    WhyPayouts internal pay;

    function setUp() public virtual {
        vm.warp(T0);
        token = new WhyToken("Test", "TEST", SUPPLY, OWNER);
        pay = new WhyPayouts(token, OWNER, POSTER, GUARDIAN, T0, MAX, WAIT);
        vm.prank(OWNER);
        assert(token.transfer(address(pay), 100_000 ether));
    }

    function eq(uint256 a, uint256 b, string memory what) internal pure {
        require(a == b, what);
    }

    function yes(bool ok, string memory what) internal pure {
        require(ok, what);
    }

    // ---------------------------------------------------- lists for the tests

    function sum(Line[] memory lines) internal pure returns (uint256 total) {
        for (uint256 i; i < lines.length; ++i) {
            total += lines[i].total;
        }
    }

    /// The tree as `payout/src/tree.mjs` builds it: leaves sorted, in an array.
    function treeOf(WhyPayouts to, Line[] memory lines) internal view returns (bytes32[] memory tree) {
        uint256 n = lines.length;
        bytes32[] memory leaves = new bytes32[](n);
        for (uint256 i; i < n; ++i) {
            bytes32 leaf = to.leafOf(lines[i].account, lines[i].total);
            uint256 j = i;
            for (; j > 0 && leaves[j - 1] > leaf; --j) {
                leaves[j] = leaves[j - 1];
            }
            leaves[j] = leaf;
        }
        tree = new bytes32[](2 * n - 1);
        for (uint256 i; i < n; ++i) {
            tree[tree.length - 1 - i] = leaves[i];
        }
        for (uint256 i = tree.length - n; i > 0; --i) {
            (bytes32 a, bytes32 b) = (tree[2 * i - 1], tree[2 * i]);
            tree[i - 1] = a < b ? keccak256(abi.encode(a, b)) : keccak256(abi.encode(b, a));
        }
    }

    function proofOf(bytes32[] memory tree, bytes32 leaf) internal pure returns (bytes32[] memory proof) {
        uint256 at = tree.length;
        for (uint256 i = tree.length / 2; i < tree.length; ++i) {
            if (tree[i] == leaf) at = i;
        }
        require(at < tree.length, "not in the tree");
        uint256 depth;
        for (uint256 i = at; i > 0; i = (i - 1) / 2) {
            ++depth;
        }
        proof = new bytes32[](depth);
        for (uint256 d; at > 0; at = (at - 1) / 2) {
            proof[d++] = tree[at % 2 == 1 ? at + 1 : at - 1];
        }
    }

    function post(Line[] memory lines) internal returns (bytes32 root) {
        root = treeOf(pay, lines)[0];
        vm.prank(POSTER);
        pay.postRoot(root, sum(lines));
    }

    /// Post a list and let its wait pass.
    function postAndWait(Line[] memory lines) internal {
        post(lines);
        vm.warp(block.timestamp + WAIT);
    }

    function claim(Line[] memory lines, uint256 i) internal returns (uint256) {
        bytes32[] memory proof = proofOf(treeOf(pay, lines), pay.leafOf(lines[i].account, lines[i].total));
        return pay.claim(lines[i].account, lines[i].total, proof);
    }

    function lines3(uint256 a, uint256 b, uint256 c) internal pure returns (Line[] memory lines) {
        lines = new Line[](3);
        lines[0] = Line(ANN, a);
        lines[1] = Line(BEN, b);
        lines[2] = Line(CAT, c);
    }

    function weeksLater(uint256 n) internal {
        vm.warp(block.timestamp + n * 1 weeks);
    }
}
