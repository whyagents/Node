// SPDX-License-Identifier: MIT
pragma solidity 0.8.34;

import {Ownable} from "@openzeppelin/contracts/access/Ownable.sol";
import {ERC20} from "@openzeppelin/contracts/token/ERC20/ERC20.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {IERC20Errors} from "@openzeppelin/contracts/interfaces/draft-IERC6093.sol";
import {Base, Line} from "./Base.sol";
import {WhyPayouts} from "../src/WhyPayouts.sol";
import {WhyToken} from "../src/WhyToken.sol";

contract WhyPayoutsTest is Base {
    bytes32 private constant ROOT = keccak256("root");

    // ------------------------------------------------------------------- token

    function test_token_isAFixedSupplyInOneHand() public view {
        eq(token.totalSupply(), SUPPLY, "supply");
        eq(token.balanceOf(OWNER) + token.balanceOf(address(pay)), SUPPLY, "nobody else holds any");
        eq(token.decimals(), 18, "decimals");
    }

    function test_token_hasNoOwnerMintBurnPauseOrPermit() public {
        string[12] memory calls = [
            "owner()",
            "mint(address,uint256)",
            "mint(uint256)",
            "burn(uint256)",
            "burn(address,uint256)",
            "pause()",
            "paused()",
            "permit(address,address,uint256,uint256,uint8,bytes32,bytes32)",
            "transferOwnership(address)",
            "upgradeToAndCall(address,bytes)",
            "blacklist(address)",
            "setName(string)"
        ];
        for (uint256 i; i < calls.length; ++i) {
            vm.prank(OWNER);
            (bool ok,) = address(token).call(abi.encodeWithSignature(calls[i], OWNER, 1, 1, 1, 1, 1, 1));
            yes(!ok, calls[i]);
        }
    }

    // ------------------------------------------------------------------- setup

    function make(IERC20 t, address o, address p, address g, uint256 start, uint256 max, uint256 wait)
        private
        returns (WhyPayouts)
    {
        return new WhyPayouts(t, o, p, g, start, max, wait);
    }

    function test_setup_refusesMistakes() public {
        bytes4 bad = WhyPayouts.BadSetup.selector;
        vm.expectRevert(bad); // a placeholder instead of a token
        make(IERC20(address(0)), OWNER, POSTER, GUARDIAN, T0, MAX, WAIT);
        vm.expectRevert(bad); // a wallet instead of a token
        make(IERC20(ANN), OWNER, POSTER, GUARDIAN, T0, MAX, WAIT);
        vm.expectRevert(abi.encodeWithSelector(Ownable.OwnableInvalidOwner.selector, address(0)));
        make(token, address(0), POSTER, GUARDIAN, T0, MAX, WAIT);
        vm.expectRevert(bad);
        make(token, OWNER, address(0), GUARDIAN, T0, MAX, WAIT);
        vm.expectRevert(bad);
        make(token, OWNER, POSTER, address(0), T0, MAX, WAIT);
        vm.expectRevert(bad); // one key for both duties
        make(token, OWNER, POSTER, POSTER, T0, MAX, WAIT);
        vm.expectRevert(bad);
        make(token, OWNER, OWNER, GUARDIAN, T0, MAX, WAIT);
        vm.expectRevert(bad);
        make(token, OWNER, POSTER, OWNER, T0, MAX, WAIT);
        vm.expectRevert(bad); // milliseconds instead of seconds: nothing could ever be posted
        make(token, OWNER, POSTER, GUARDIAN, T0 * 1000, MAX, WAIT);
        vm.expectRevert(bad); // a number with too many zeros
        make(token, OWNER, POSTER, GUARDIAN, T0, SUPPLY + 1, WAIT);
        make(token, OWNER, POSTER, GUARDIAN, T0 + 365 days, SUPPLY, WAIT);
        vm.expectRevert(bad); // a forgotten date would lift the ceiling
        make(token, OWNER, POSTER, GUARDIAN, 0, MAX, WAIT);
        vm.expectRevert(bad);
        make(token, OWNER, POSTER, GUARDIAN, T0, 0, WAIT);
        vm.expectRevert(bad);
        make(token, OWNER, POSTER, GUARDIAN, T0, MAX, 3 days - 1);
        vm.expectRevert(bad);
        make(token, OWNER, POSTER, GUARDIAN, T0, MAX, 30 days + 1);
        make(token, OWNER, POSTER, GUARDIAN, T0, MAX, 3 days);
    }

    function test_setup_deployerHoldsNoRole() public {
        yes(pay.owner() == OWNER && pay.poster() == POSTER && pay.guardian() == GUARDIAN, "roles");
        vm.expectRevert(WhyPayouts.NotAllowed.selector);
        pay.postRoot(ROOT, 0);
        vm.expectRevert(WhyPayouts.NotAllowed.selector);
        pay.pause();
    }

    // -------------------------------------------------- who may do what: a table

    function tryAs(address who, bytes memory call) private returns (bool ok) {
        vm.prank(who);
        (ok,) = address(pay).call(call);
    }

    /// Everybody tries everything. The letters say who must succeed.
    function test_roles_onlyTheRightKeyWorks() public {
        weeksLater(2);
        address[4] memory who = [OWNER, POSTER, GUARDIAN, STRANGER];
        for (uint256 i; i < 4; ++i) {
            (bool o, bool p, bool g) = (i == 0, i == 1, i == 2);
            setUp();
            weeksLater(2);
            yes(tryAs(who[i], abi.encodeCall(pay.postRoot, (ROOT, 1))) == p, "postRoot");
            if (!p) {
                vm.prank(POSTER);
                pay.postRoot(ROOT, 1);
            }
            yes(tryAs(who[i], abi.encodeCall(pay.cancelWaiting, ())) == (o || p || g), "cancelWaiting");
            yes(tryAs(who[i], abi.encodeCall(pay.pause, ())) == (o || g), "pause");
            yes(tryAs(who[i], abi.encodeCall(pay.unpause, ())) == o, "unpause");
            yes(tryAs(who[i], abi.encodeCall(pay.setPoster, (ANN))) == o, "setPoster");
            yes(tryAs(who[i], abi.encodeCall(pay.setGuardian, (BEN))) == o, "setGuardian");
            yes(tryAs(who[i], abi.encodeCall(pay.announceRecovery, (1))) == o, "announceRecovery");
            if (!o) {
                vm.prank(OWNER);
                pay.announceRecovery(1);
            }
            vm.warp(block.timestamp + 14 days);
            yes(tryAs(who[i], abi.encodeCall(pay.recover, ())) == o, "recover");
            yes(tryAs(who[i], abi.encodeCall(pay.cancelRecovery, ())) == o, "cancelRecovery");
            yes(tryAs(who[i], abi.encodeCall(pay.transferOwnership, (CAT))) == o, "transferOwnership");
            yes(!tryAs(who[i], abi.encodeCall(pay.renounceOwnership, ())), "renounceOwnership");
        }
    }

    function test_roles_ownerMovesInTwoSteps() public {
        vm.prank(OWNER);
        pay.transferOwnership(CAT);
        yes(pay.owner() == OWNER, "not before it is accepted");
        vm.expectRevert(abi.encodeWithSelector(Ownable.OwnableUnauthorizedAccount.selector, STRANGER));
        vm.prank(STRANGER);
        pay.acceptOwnership();
        vm.prank(CAT);
        pay.acceptOwnership();
        yes(pay.owner() == CAT, "accepted");
    }

    function test_roles_posterAndGuardianStayApart() public {
        vm.startPrank(OWNER);
        vm.expectRevert(WhyPayouts.BadSetup.selector);
        pay.setPoster(GUARDIAN);
        vm.expectRevert(WhyPayouts.BadSetup.selector);
        pay.setGuardian(POSTER);
        // Both can be switched off, in either order.
        pay.setGuardian(address(0));
        pay.setPoster(address(0));
        pay.setPoster(POSTER);
        pay.setPoster(address(0));
        pay.setGuardian(address(0));
        vm.stopPrank();
    }

    /// A false list slipped through, and paid its maker. The next honest list is
    /// posted with a total that is higher by what was lost, and everybody is paid.
    function test_repair_afterAFalseListThatPaid() public {
        weeksLater(4);
        Line[] memory lines = lines3(10 ether, 20 ether, 30 ether);
        postAndWait(lines);
        claim(lines, 0);
        Line[] memory junk = new Line[](1);
        junk[0] = Line(STRANGER, 3 * MAX - 10 ether);
        bytes32 junkRoot = treeOf(pay, junk)[0];
        vm.prank(POSTER);
        pay.postRoot(junkRoot, 3 * MAX);
        vm.warp(block.timestamp + WAIT);
        claim(junk, 0);

        vm.startPrank(OWNER);
        pay.pause();
        pay.setPoster(ANN);
        vm.stopPrank();
        bytes32 root = treeOf(pay, lines)[0];
        vm.expectRevert(abi.encodeWithSelector(WhyPayouts.TotalFell.selector, 60 ether, 3 * MAX));
        vm.prank(ANN);
        pay.postRoot(root, 60 ether);
        vm.prank(ANN);
        pay.postRoot(root, 60 ether + 3 * MAX);
        vm.warp(block.timestamp + WAIT);
        vm.prank(OWNER);
        pay.unpause();
        claim(lines, 1);
        claim(lines, 2);
        eq(token.balanceOf(BEN) + token.balanceOf(CAT), 50 ether, "everybody is paid");
    }

    // ----------------------------------------------------------------- posting

    function test_post_ceilingFollowsTheCalendar() public {
        eq(pay.ceiling(), 0, "week 0 has not ended");
        vm.warp(T0 - 1);
        eq(pay.ceiling(), 0, "before the start");
        vm.warp(T0 + 1 weeks - 1);
        eq(pay.ceiling(), 0, "one second early");
        vm.warp(T0 + 1 weeks);
        eq(pay.ceiling(), MAX, "one week");
        vm.expectRevert(abi.encodeWithSelector(WhyPayouts.AboveCeiling.selector, MAX + 1, MAX));
        vm.prank(POSTER);
        pay.postRoot(ROOT, MAX + 1);
        vm.prank(POSTER);
        pay.postRoot(ROOT, MAX);
    }

    /// The first design jammed here: weeks missed or cancelled cost nothing now.
    function test_post_missedAndCancelledWeeksCostNothing() public {
        weeksLater(6);
        vm.prank(POSTER);
        pay.postRoot(ROOT, 6 * MAX);
        vm.prank(GUARDIAN);
        pay.cancelWaiting();
        vm.prank(POSTER);
        pay.postRoot(ROOT, 6 * MAX);
        (, uint256 total, uint256 from) = pay.waitingList();
        eq(total, 6 * MAX, "all six weeks in one list");
        eq(from, block.timestamp + WAIT, "a full wait again");
    }

    function test_post_refusesEmptyFallingAndSecondLists() public {
        weeksLater(2);
        vm.startPrank(POSTER);
        vm.expectRevert(WhyPayouts.EmptyRoot.selector);
        pay.postRoot(0, 1);
        pay.postRoot(ROOT, 10);
        vm.expectRevert(WhyPayouts.ListWaiting.selector);
        pay.postRoot(ROOT, 11);
        vm.warp(block.timestamp + WAIT);
        vm.expectRevert(abi.encodeWithSelector(WhyPayouts.TotalFell.selector, 9, 10));
        pay.postRoot(ROOT, 9);
        pay.postRoot(ROOT, 10);
        vm.stopPrank();
    }

    function test_post_listChangesExactlyOnTime() public {
        weeksLater(3);
        Line[] memory first = lines3(10, 20, 30);
        postAndWait(first);
        weeksLater(1);
        Line[] memory second = lines3(15, 20, 30);
        bytes32 root = post(second);
        vm.warp(block.timestamp + WAIT - 1);
        (bytes32 now_,) = pay.currentList();
        yes(now_ != root, "one second early the old list counts");
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        this.claimFor(second, 0);
        eq(claim(first, 0), 10, "old list");
        vm.warp(block.timestamp + 1);
        (now_,) = pay.currentList();
        yes(now_ == root, "on the second the new one does");
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        this.claimFor(first, 0);
        eq(claim(second, 0), 5, "new list, only the difference");
        eq(claim(second, 1), 20, "a line that did not change");
        (,, uint256 from) = pay.waitingList();
        eq(from, 0, "nothing waits");
    }

    function claimFor(Line[] memory lines, uint256 i) external returns (uint256) {
        bytes32[] memory proof = proofOf(treeOf(pay, lines), pay.leafOf(lines[i].account, lines[i].total));
        return pay.claim(lines[i].account, lines[i].total, proof);
    }

    // -------------------------------------------------------------- cancelling

    function test_cancel_worksUntilTheListCounts() public {
        weeksLater(2);
        Line[] memory old = lines3(1, 2, 3);
        postAndWait(old);
        weeksLater(1);
        Line[] memory bad = new Line[](1);
        bad[0] = Line(STRANGER, 500);
        post(bad);
        vm.warp(block.timestamp + WAIT - 1);
        vm.prank(GUARDIAN);
        pay.cancelWaiting();
        weeksLater(1);
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        this.claimFor(bad, 0);
        eq(claim(old, 2), 3, "the old list still pays");
        vm.expectRevert(WhyPayouts.NoListWaiting.selector);
        vm.prank(GUARDIAN);
        pay.cancelWaiting();
    }

    function test_cancel_neverTouchesAListThatCounts() public {
        weeksLater(2);
        postAndWait(lines3(1, 2, 3));
        address[3] memory who = [OWNER, POSTER, GUARDIAN];
        for (uint256 i; i < 3; ++i) {
            vm.expectRevert(WhyPayouts.NoListWaiting.selector);
            vm.prank(who[i]);
            pay.cancelWaiting();
        }
        (, uint256 total) = pay.currentList();
        eq(total, 6, "still there");
    }

    /// The answer to a stolen poster key, in one step.
    function test_cancel_newPosterDropsTheOldOnesList() public {
        weeksLater(2);
        vm.prank(POSTER);
        pay.postRoot(ROOT, 2 * MAX);
        vm.prank(OWNER);
        pay.setPoster(ANN);
        (bytes32 root,,) = pay.waitingList();
        yes(root == 0, "dropped");
        vm.expectRevert(WhyPayouts.NotAllowed.selector);
        vm.prank(POSTER);
        pay.postRoot(ROOT, 1);
        vm.prank(ANN);
        pay.postRoot(ROOT, 1);
        vm.warp(block.timestamp + WAIT);
        vm.prank(OWNER);
        pay.setPoster(address(0));
        (, uint256 total) = pay.currentList();
        eq(total, 1, "a list that already counts stays");
    }

    // ------------------------------------------------------------------ claims

    function test_claim_paysTheWalletWhoeverSendsIt() public {
        weeksLater(2);
        Line[] memory lines = lines3(10, 20, 30);
        postAndWait(lines);
        vm.prank(STRANGER);
        claim(lines, 1);
        eq(token.balanceOf(BEN), 20, "wallet");
        eq(token.balanceOf(STRANGER), 0, "sender");
        eq(pay.claimedTotal(), 20, "total");
        vm.expectRevert(WhyPayouts.NothingToClaim.selector);
        this.claimFor(lines, 1);
    }

    function test_claim_onlyTheExactLineCounts() public {
        weeksLater(2);
        Line[] memory lines = lines3(10, 20, 30);
        postAndWait(lines);
        bytes32[] memory proof = proofOf(treeOf(pay, lines), pay.leafOf(ANN, 10));
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(ANN, 11, proof);
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(BEN, 10, proof);
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(ANN, 10, new bytes32[](0));
        proof[0] = bytes32(uint256(proof[0]) ^ 1);
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(ANN, 10, proof);
    }

    function test_claim_nothingCountsBeforeTheFirstList() public {
        weeksLater(1);
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(ANN, 1, new bytes32[](0));
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(ANN, 0, new bytes32[](0));
    }

    function test_claim_listOfOneHasNoProof() public {
        weeksLater(2);
        Line[] memory one = new Line[](1);
        one[0] = Line(ANN, 7);
        postAndWait(one);
        eq(pay.claim(ANN, 7, new bytes32[](0)), 7, "paid");
    }

    function test_claim_listForAnotherPlaceIsWorthless() public {
        weeksLater(2);
        WhyPayouts other = new WhyPayouts(token, OWNER, POSTER, GUARDIAN, T0, MAX, WAIT);
        Line[] memory one = new Line[](1);
        one[0] = Line(ANN, 7);
        bytes32 foreign = treeOf(other, one)[0];
        yes(foreign != treeOf(pay, one)[0], "contract is part of the line");
        vm.prank(POSTER);
        pay.postRoot(foreign, 7);
        vm.warp(block.timestamp + WAIT);
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(ANN, 7, new bytes32[](0));
        bytes32 here = pay.leafOf(ANN, 7);
        vm.chainId(999);
        yes(here != pay.leafOf(ANN, 7), "chain is part of the line");
    }

    function test_claim_neverMoreThanTheListsTotal() public {
        weeksLater(2);
        Line[] memory lines = lines3(10, 20, 30);
        bytes32 root = treeOf(pay, lines)[0];
        vm.prank(POSTER);
        pay.postRoot(root, 35); // the lines add up to 60
        vm.warp(block.timestamp + WAIT);
        claim(lines, 0);
        claim(lines, 1);
        vm.expectRevert(WhyPayouts.AboveListTotal.selector);
        this.claimFor(lines, 2);
    }

    function test_claim_waitsWhenTheContractIsShort() public {
        weeksLater(200);
        Line[] memory lines = lines3(90_000 ether, 20_000 ether, 1);
        postAndWait(lines);
        claim(lines, 0);
        vm.expectRevert(
            abi.encodeWithSelector(
                IERC20Errors.ERC20InsufficientBalance.selector, address(pay), 10_000 ether, 20_000 ether
            )
        );
        this.claimFor(lines, 1);
        eq(pay.claimed(BEN), 0, "nothing noted");
        vm.prank(OWNER);
        assert(token.transfer(address(pay), 10_000 ether));
        eq(claim(lines, 1), 20_000 ether, "after a top-up");
    }

    // ------------------------------------------------------------------- pause

    function test_pause_stopsClaimsAndNothingElse() public {
        weeksLater(3);
        Line[] memory lines = lines3(10, 20, 30);
        postAndWait(lines);
        vm.prank(GUARDIAN);
        pay.pause();
        vm.expectRevert(WhyPayouts.ClaimsPaused.selector);
        this.claimFor(lines, 0);
        weeksLater(1);
        post(lines3(11, 20, 30));
        vm.prank(GUARDIAN);
        pay.cancelWaiting();
        vm.startPrank(OWNER);
        pay.setGuardian(BEN);
        pay.announceRecovery(1);
        pay.cancelRecovery();
        pay.unpause();
        vm.stopPrank();
        eq(claim(lines, 0), 10, "claims again");
    }

    function test_pause_doesNotStopTheClockOfAWaitingList() public {
        weeksLater(2);
        Line[] memory lines = lines3(10, 20, 30);
        bytes32 root = post(lines);
        vm.prank(GUARDIAN);
        pay.pause();
        vm.warp(block.timestamp + WAIT);
        (bytes32 now_,) = pay.currentList();
        yes(now_ == root, "it counts once the pause is lifted");
    }

    // ---------------------------------------------------------------- recovery

    function test_recovery_needsNoticeAndGoesToTheOwner() public {
        vm.expectRevert(WhyPayouts.NoRecoveryDue.selector);
        vm.prank(OWNER);
        pay.recover();
        vm.prank(OWNER);
        pay.announceRecovery(40 ether);
        vm.warp(block.timestamp + 14 days - 1);
        vm.expectRevert(WhyPayouts.NoRecoveryDue.selector);
        vm.prank(OWNER);
        pay.recover();
        vm.warp(block.timestamp + 1);
        uint256 before = token.balanceOf(OWNER);
        vm.prank(OWNER);
        pay.recover();
        eq(token.balanceOf(OWNER), before + 40 ether, "owner");
        vm.expectRevert(WhyPayouts.NoRecoveryDue.selector); // one notice, one recovery
        vm.prank(OWNER);
        pay.recover();
    }

    function test_recovery_oldNoticeIsNoLicence() public {
        vm.startPrank(OWNER);
        pay.announceRecovery(1);
        vm.warp(block.timestamp + 28 days + 1);
        vm.expectRevert(WhyPayouts.NoRecoveryDue.selector);
        pay.recover();
        pay.announceRecovery(1);
        pay.cancelRecovery();
        vm.warp(block.timestamp + 14 days);
        vm.expectRevert(WhyPayouts.NoRecoveryDue.selector);
        pay.recover();
        vm.stopPrank();
    }

    function test_recovery_takesNoMoreThanIsThere() public {
        vm.startPrank(OWNER);
        pay.announceRecovery(type(uint256).max);
        vm.warp(block.timestamp + 14 days);
        pay.recover();
        vm.stopPrank();
        eq(token.balanceOf(OWNER), SUPPLY, "everything, and no failure");
    }

    // ------------------------------------------------------- a token that bites

    function test_claim_callingBackInCannotPayTwice() public {
        Biter biter = new Biter();
        WhyPayouts p = new WhyPayouts(biter, OWNER, POSTER, GUARDIAN, T0, MAX, WAIT);
        biter.fill(address(p));
        weeksLater(2);
        bytes32 root = p.leafOf(ANN, 7);
        vm.prank(POSTER);
        p.postRoot(root, 70);
        vm.warp(block.timestamp + WAIT);
        biter.arm(p, ANN, 7);
        p.claim(ANN, 7, new bytes32[](0));
        eq(biter.balanceOf(ANN), 7, "once");
        yes(biter.refused(), "the second try was refused");
    }

    // ------------------------------------------------------------ random inputs

    function testFuzz_everyWalletGetsExactlyItsLine(uint256 seed, uint8 size) public {
        uint256 n = uint256(size) % 24 + 1;
        weeksLater(60);
        Line[] memory lines = new Line[](n);
        for (uint256 i; i < n; ++i) {
            // forge-lint: disable-next-line(unsafe-typecast)
            lines[i].account = address(uint160(uint256(keccak256(abi.encode(seed, i)))));
            lines[i].total = uint256(keccak256(abi.encode(seed, i, "first"))) % (MAX / 2) + 1;
        }
        postAndWait(lines);
        for (uint256 i; i < n; i += 2) {
            eq(claim(lines, i), lines[i].total, "first list");
        }
        weeksLater(1);
        for (uint256 i; i < n; ++i) {
            lines[i].total += uint256(keccak256(abi.encode(seed, i, "second"))) % (MAX / 2) + 1;
        }
        postAndWait(lines);
        for (uint256 i = n; i > 0; --i) {
            claim(lines, i - 1);
            eq(token.balanceOf(lines[i - 1].account), lines[i - 1].total, "lifetime total");
        }
        eq(pay.claimedTotal(), sum(lines), "all of it, no more");
    }

    function testFuzz_strangersGetNothing(address who, uint256 amount, bytes32[] calldata proof) public {
        weeksLater(2);
        postAndWait(lines3(10, 20, 30));
        vm.expectRevert(WhyPayouts.NotOnTheList.selector);
        pay.claim(who, amount, proof);
    }

    function testFuzz_ceilingHolds(uint32 wait, uint256 total) public {
        vm.warp(T0 + wait);
        uint256 most = uint256(wait) / 1 weeks * MAX;
        if (total > most) vm.expectRevert(abi.encodeWithSelector(WhyPayouts.AboveCeiling.selector, total, most));
        vm.prank(POSTER);
        pay.postRoot(ROOT, total);
    }
}

/// Tries to claim a second time in the middle of the first payment.
contract Biter is ERC20 {
    WhyPayouts private to;
    address private account;
    uint256 private total;
    bool public refused;

    constructor() ERC20("Biter", "BITE") {
        _mint(msg.sender, 1_000 ether);
    }

    function fill(address a) external {
        _mint(a, 1_000);
    }

    function arm(WhyPayouts to_, address account_, uint256 total_) external {
        (to, account, total) = (to_, account_, total_);
    }

    function _update(address from, address at, uint256 value) internal override {
        super._update(from, at, value);
        if (address(to) != address(0) && from == address(to) && !refused) {
            try to.claim(account, total, new bytes32[](0)) {}
            catch {
                refused = true;
            }
        }
    }
}
