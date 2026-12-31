/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstOptChainExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsNonNullExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.miscs.Swc4jAstOptCall;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for optional chaining expressions.
 * <p>
 * Handles optional member access (a?.b) and optional calls (a?.()).
 * Implements short-circuit evaluation where if any optional link is null,
 * the entire chain evaluates to null.
 * <p>
 * Example: {@code a?.b?.c} compiles to:
 * <pre>
 * 1. Evaluate 'a'
 * 2. If null, return null (short-circuit)
 * 3. Access 'b'
 * 4. If null, return null (short-circuit)
 * 5. Access 'c'
 * </pre>
 */
public final class OptionalChainExpressionProcessor extends BaseAstProcessor<Swc4jAstOptChainExpr> {
    private static final String FUNCTION_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils";

    /**
     * Constructs a new OptionalChainExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public OptionalChainExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static ISwc4jAstExpr getCallee(Swc4jAstOptCall call) {
        ISwc4jAstExpr callee = AstUtils.stripParentheses(call.getCallee());
        while (callee instanceof Swc4jAstTsNonNullExpr assertion) {
            callee = AstUtils.stripParentheses(assertion.getExpr());
        }
        return callee;
    }

    private static void addNullBranch(CodeBuilder code, List<Integer> nullBranches) {
        if (!TypeConversionUtils.isPrimitiveType(code.getTopType())) {
            code.dup();
            nullBranches.add(code.getCurrentOffset());
            code.ifnull(0);
        }
    }

    /**
     * Get the member that a call calls, which can be in an optional chain of its own.
     */
    private static Swc4jAstMemberExpr getMember(ISwc4jAstExpr callee) {
        if (callee instanceof Swc4jAstOptChainExpr optChainExpr) {
            return optChainExpr.getBase() instanceof Swc4jAstMemberExpr memberExpr ? memberExpr : null;
        }
        return callee instanceof Swc4jAstMemberExpr memberExpr ? memberExpr : null;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        int depth = code.getStackDepth();
        List<Integer> nullBranches = new ArrayList<>();
        String type = generateChain(code, classWriter, optChainExpr, nullBranches);
        if (code.getStackDepth() == depth) {
            code.aconst_null(); // The call returns nothing
        } else if (TypeConversionUtils.isPrimitiveType(type)) {
            TypeConversionUtils.boxPrimitiveType(code, classWriter, type, TypeConversionUtils.getWrapperType(type));
        }
        if (!nullBranches.isEmpty()) {
            List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
            CodeGeneratorUtils.patchBranches(code, nullBranches);
            // The receiver is null, so the chain is null as well, whatever its type is
            code.pop();
            code.aconst_null();
            CodeGeneratorUtils.patchBranches(code, endBranches);
        }
    }

    private String generateCall(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            Swc4jAstOptCall optCall,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        CallExpressionProcessor callProcessor = compiler.getCallExpressionProcessor();
        List<Swc4jAstExprOrSpread> args = optCall.getArgs();
        ISwc4jAstExpr callee = getCallee(optCall);
        String type = inferCallType(optChainExpr, optCall).type();
        Swc4jAstMemberExpr memberExpr = getMember(callee);
        if (isDynamicOptionalCall(optChainExpr, memberExpr)) {
            generateDynamicCall(code, classWriter, memberExpr, callee, args, nullBranches);
            return type;
        }
        var location = memberExpr == null ? null : ValueLocation.of(compiler, memberExpr);
        boolean optionalMethod = location != null && location.isOptionalMethod();
        boolean isMethod = memberExpr != null && (optionalMethod || !isFunctionField(memberExpr));
        if (!isMethod && memberExpr != null && args.isEmpty() && !optChainExpr.isOptional()
                && "toString".equals(compiler.getTypeResolver().extractMemberExprPropName(memberExpr))) {
            // value?.toString() may use the inherited conversion even without a function property.
            isMethod = true;
        }
        if (!isMethod && memberExpr != null && memberExpr.getProp() instanceof Swc4jAstComputedPropName
                && compiler.getTypeResolver().extractMemberExprPropName(memberExpr) != null) {
            // A bracket lookup can also yield a bound function. Only a declared overload needs
            // the direct call path, which converts the implementation result to the selected type.
            var method = callProcessor.getMemberProcessor().findMethod(optChainExpr, memberExpr, args);
            isMethod = method != null && method.declaration() != method.methodInfo();
        }
        if (isMethod && ValueLocation.getClassReference(compiler, memberExpr.getObj()) != null) {
            callProcessor.generateCall(code, classWriter, optChainExpr, memberExpr, args, optCall.getTypeArgs(), null);
        } else if (isMethod) {
            generateReceiver(code, classWriter, memberExpr.getObj(), nullBranches);
            if (callee instanceof Swc4jAstOptChainExpr calleeChain && calleeChain.isOptional()) {
                // In a.m?.(), only the method can be missing, but its class has it
                addNullBranch(code, nullBranches);
            }
            callProcessor.getMemberProcessor().generate(
                    code, classWriter, optChainExpr, memberExpr, args, optCall.getTypeArgs(), null, true,
                    optionalMethod && optChainExpr.isOptional() ? nullBranches : null);
        } else if (callee instanceof Swc4jAstIdent ident && compiler.getTypeResolver().getVariableType(ident.getSym()) == null
                && CallUtils.getFunctionOwner(compiler, ident.getSym()) != null) {
            // A declared function is always present. Use the same overload as a direct call.
            callProcessor.generateCall(code, classWriter, optChainExpr, callee, args, optCall.getTypeArgs(), null);
        } else {
            GenericTypeInfo.ElementType functionType = compiler.getTypeResolver().inferElementType(callee);
            if (callProcessor.getFunctionalInterfaceProcessor().getReturnType(functionType.type()) == null) {
                callProcessor.generateCall(
                        code, classWriter, optChainExpr, callee, args, optCall.getTypeArgs(), null); // A standalone function
                return type;
            }
            generateReceiver(code, classWriter, callee, nullBranches);
            if (optChainExpr.isOptional()) {
                addNullBranch(code, nullBranches);
            }
            callProcessor.getFunctionalInterfaceProcessor().generateCall(code, classWriter, optChainExpr,
                    callProcessor.getFunctionalInterfaceProcessor().resolveTypeArguments(
                            functionType, optCall.getTypeArgs(), args), args);
        }
        return type;
    }

    /**
     * Generate a chain or a part of it. The branches for null leave the null receiver on the stack.
     *
     * @return the type of the value on the stack
     */
    private String generateChain(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        if (optChainExpr.getBase() instanceof Swc4jAstMemberExpr memberExpr) {
            return generateMember(code, classWriter, optChainExpr, memberExpr, nullBranches);
        }
        if (optChainExpr.getBase() instanceof Swc4jAstOptCall optCall) {
            return generateCall(code, classWriter, optChainExpr, optCall, nullBranches);
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), optChainExpr,
                "The optional chain is not supported: " + AstUtils.getSourceText(compiler, optChainExpr));
    }

    private String generateMember(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstOptChainExpr optChainExpr,
            Swc4jAstMemberExpr memberExpr,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.getClassReference(compiler, memberExpr.getObj()) != null
                ? ValueLocation.of(compiler, memberExpr)
                : ValueLocation.of(compiler, memberExpr, compiler.getTypeResolver().inferElementType(memberExpr.getObj()),
                (receiver, writer) -> {
                    generateReceiver(receiver, writer, memberExpr.getObj(), nullBranches);
                    if (optChainExpr.isOptional()) {
                        addNullBranch(receiver, nullBranches);
                    }
                });
        if (location == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), memberExpr, "Cannot resolve member '"
                    + memberExpr.getProp() + "' on type " + TypeConversionUtils.descriptorToTypeName(
                    compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj())));
        }
        location.generateValue(code, classWriter);
        return location.getType();
    }

    /** Leave the last receiver on the stack. A skipped link also skips the final key. */
    public void generateDeleteReceiver(CodeBuilder code, ClassWriter classWriter, Swc4jAstOptChainExpr chain,
                                       Swc4jAstMemberExpr member, List<Integer> skipped) throws Swc4jByteCodeCompilerException {
        generateReceiver(code, classWriter, member.getObj(), skipped);
        if (chain.isOptional()) {
            addNullBranch(code, skipped);
        }
    }

    private void generateDynamicCall(CodeBuilder code, ClassWriter classWriter, Swc4jAstMemberExpr memberExpr,
                                     ISwc4jAstExpr callee, List<Swc4jAstExprOrSpread> args, List<Integer> nullBranches)
            throws Swc4jByteCodeCompilerException {
        // The chosen member has no statically known signature. Read it before evaluating any arguments.
        generateReceiver(code, classWriter, memberExpr.getObj(), nullBranches);
        if (callee instanceof Swc4jAstOptChainExpr chain && chain.isOptional()) {
            addNullBranch(code, nullBranches);
        }
        var key = (Swc4jAstComputedPropName) memberExpr.getProp();
        ValueLocation.generateRecordKey(compiler, code, classWriter, key.getExpr(), null);
        var cp = classWriter.getConstantPool();
        code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils",
                "getMember", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"));
        addNullBranch(code, nullBranches);
        var arguments = CallUtils.inferArguments(compiler, args, "optional calls");
        CodeGeneratorUtils.loadInt(code, classWriter, arguments.size());
        CodeGeneratorUtils.newArray(code, classWriter, ConstantJavaType.LJAVA_LANG_OBJECT);
        for (int i = 0; i < arguments.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            Argument argument = arguments.get(i);
            if (Argument.TYPE_UNDEFINED.equals(argument.type())) {
                code.getstatic(cp.addFieldRef(FUNCTION_API_UTILS, "OMITTED", ConstantJavaType.LJAVA_LANG_OBJECT));
            } else {
                compiler.getExpressionProcessor().generateValue(code, classWriter, argument.expr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                if (argument.undefinedOnly()) {
                    code.dup();
                    List<Integer> present = List.of(code.getCurrentOffset());
                    code.ifnonnull(0);
                    code.pop();
                    code.getstatic(cp.addFieldRef(FUNCTION_API_UTILS, "OMITTED", ConstantJavaType.LJAVA_LANG_OBJECT));
                    CodeGeneratorUtils.patchBranches(code, present);
                }
            }
            code.aastore();
        }
        code.invokestatic(cp.addMethodRef(FUNCTION_API_UTILS,
                "call", "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;"));
    }

    private void generateReceiver(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr receiver,
            List<Integer> nullBranches) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerReceiver = receiver;
        while (innerReceiver instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            // A non-null assertion does not end the chain, but parentheses do
            innerReceiver = tsNonNullExpr.getExpr();
        }
        if (innerReceiver instanceof Swc4jAstOptChainExpr nestedChain) {
            String type = generateChain(code, classWriter, nestedChain, nullBranches);
            if (TypeConversionUtils.isPrimitiveType(type)) {
                TypeConversionUtils.boxPrimitiveType(code, classWriter, type, TypeConversionUtils.getWrapperType(type));
            }
        } else {
            compiler.getExpressionProcessor().generateValue(code, classWriter, receiver, null);
        }
    }

    private GenericTypeInfo.ElementType inferCallType(Swc4jAstOptChainExpr optChainExpr, Swc4jAstOptCall optCall)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr callee = getCallee(optCall);
        Swc4jAstMemberExpr memberExpr = getMember(callee);
        if (isDynamicOptionalCall(optChainExpr, memberExpr)) {
            return GenericTypeInfo.ElementType.OBJECT;
        }
        return compiler.getCallExpressionProcessor().inferElementType(
                optChainExpr, memberExpr == null ? callee : memberExpr, optCall.getArgs(), optCall.getTypeArgs());
    }

    /**
     * Infer the type of an optional chain, which is null if a part of the chain is null.
     *
     * @param optChainExpr the optional chain
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstOptChainExpr optChainExpr)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType elementType;
        if (optChainExpr.getBase() instanceof Swc4jAstMemberExpr memberExpr) {
            ValueLocation location = ValueLocation.of(compiler, memberExpr);
            elementType = location == null ? GenericTypeInfo.ElementType.OBJECT
                    : new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo());
        } else {
            elementType = inferCallType(optChainExpr, (Swc4jAstOptCall) optChainExpr.getBase());
        }
        // A call without a value has the value null
        return new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
    }

    /**
     * Infer the type of an optional chain, which can always be null.
     *
     * @param optChainExpr the optional chain
     * @return the type descriptor
     * @throws Swc4jByteCodeCompilerException if the type cannot be determined
     */
    public String inferType(Swc4jAstOptChainExpr optChainExpr) throws Swc4jByteCodeCompilerException {
        return inferElementType(optChainExpr).type();
    }

    private boolean isDynamicOptionalCall(Swc4jAstOptChainExpr chain, Swc4jAstMemberExpr member)
            throws Swc4jByteCodeCompilerException {
        return chain.isOptional() && member != null && member.getProp() instanceof Swc4jAstComputedPropName
                && compiler.getTypeResolver().extractMemberExprPropName(member) == null
                && !compiler.getTypeResolver().getOptionalMembers(compiler.getTypeResolver().inferElementType(member.getObj())).isEmpty()
                && !isFunctionField(member);
    }

    private boolean isFunctionField(Swc4jAstMemberExpr memberExpr) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.of(compiler, memberExpr);
        return location != null && compiler.getCallExpressionProcessor().getFunctionalInterfaceProcessor()
                .getReturnType(location.getType()) != null;
    }
}
