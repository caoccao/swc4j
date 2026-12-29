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


package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generates the calls of methods, functions and constructors.
 */
public final class CallUtils {
    private CallUtils() {
    }

    /**
     * Find the constructor that matches the arguments.
     *
     * @param compiler    the compiler
     * @param ast         the expression that calls the constructor
     * @param owner       the internal name of the class
     * @param args        the arguments
     * @param isDelegated true if a constructor calls it by super() or this()
     * @return the constructor
     * @throws Swc4jByteCodeCompilerException if no constructor matches or if it is not accessible
     */
    public static MemberResolver.ResolvedMethod findConstructor(
            ByteCodeCompiler compiler, ISwc4jAst ast, String owner, List<Argument> args, boolean isDelegated)
            throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedMethod constructor =
                compiler.getMemberResolver().findConstructor(ast, owner, args, isDelegated);
        if (constructor == null) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Constructor not found: " + owner.replace('/', '.') + " with argument types " + args);
        }
        return constructor;
    }

    /**
     * Find the function that matches the arguments. The functions of the innermost namespace win.
     *
     * @param compiler the compiler
     * @param ast      the expression that calls the function
     * @param name     the name of the function
     * @param args     the arguments
     * @return the function or null if no function matches
     * @throws Swc4jByteCodeCompilerException if the call is ambiguous
     */
    public static MemberResolver.ResolvedMethod findFunction(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        String owner = getFunctionOwner(compiler, name);
        return owner == null ? null : compiler.getMemberResolver().findMethod(ast, owner, name, args, null);
    }

    /**
     * Generate the arguments of a call and convert them to the parameter types. The arguments of a rest parameter are
     * packed into an array. An undefined argument without a parameter selects a default value.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param args        the arguments
     * @param methodInfo  the method
     * @throws Swc4jByteCodeCompilerException if an argument cannot be generated
     */
    public static void generateArguments(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Argument> args,
            MethodInfo methodInfo) throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        int fixedCount = paramTypes.size();
        if (methodInfo.isVarArgs()) {
            String arrayType = paramTypes.get(paramTypes.size() - 1);
            Argument lastArg = args.size() == paramTypes.size() ? args.get(args.size() - 1) : null;
            boolean isArrayPassed = lastArg != null && (lastArg.isNull()
                    || ClassHierarchyUtils.isAssignable(compiler, lastArg.type(), arrayType)
                    || !compiler.getMemberResolver().isConvertible(
                    lastArg.type(), TypeConversionUtils.getArrayElementType(arrayType))
                    && LiteralUtils.isConvertible(compiler, lastArg.expr(), arrayType));
            if (!isArrayPassed) {
                fixedCount--;
            }
        }
        for (int i = 0; i < fixedCount; i++) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(i).expr(), paramTypes.get(i),
                    methodInfo.signature().getParameterTypeInfo(i));
        }
        if (fixedCount < paramTypes.size()) {
            CodeGeneratorUtils.generateVarargsArray(compiler, code, classWriter,
                    args.stream().map(Argument::expr).toList(), fixedCount,
                    TypeConversionUtils.getArrayElementType(paramTypes.get(fixedCount)));
        }
    }

    /**
     * Generate the arguments and the invocation. The receiver of an instance method is on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param args        the arguments
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if an argument cannot be generated
     */
    public static void generateCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            List<Argument> args,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        generateArguments(compiler, code, classWriter, args, method.methodInfo());
        generateInvocation(compiler, code, classWriter, ast, method);
    }

    /**
     * Generate a call of an interface method. The receiver and the arguments are on the stack.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param owner       the internal name of the interface
     * @param name        the method name
     * @param descriptor  the method descriptor
     */
    public static void generateInterfaceCall(
            CodeBuilder code, ClassWriter classWriter, String owner, String name, String descriptor) {
        int slotCount = 1;
        for (String paramType : ScoreUtils.parseParameterDescriptors(descriptor)) {
            slotCount += CodeGeneratorUtils.getSlotSize(paramType);
        }
        code.invokeinterface(classWriter.getConstantPool().addInterfaceMethodRef(owner, name, descriptor), slotCount);
    }

    /**
     * Generate the invocation of a method. The receiver and the arguments are on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if the access to the method cannot be generated
     */
    public static void generateInvocation(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        var cp = classWriter.getConstantPool();
        String owner = method.owner();
        String name = methodInfo.methodName();
        String descriptor = methodInfo.descriptor();
        // The arguments can be on other lines than the call
        LineNumberUtils.setLineNumber(compiler, code, ast);
        if (MemberAccessorUtils.isAccessorNeeded(compiler, classWriter, methodInfo.access(), owner)) {
            MemberAccessorUtils.generateProtectedCall(compiler, code, classWriter, ast, method);
        } else if (methodInfo.isStatic()) {
            code.invokestatic(method.isInterface()
                    ? cp.addInterfaceMethodRef(owner, name, descriptor)
                    : cp.addMethodRef(owner, name, descriptor));
        } else if (ConstantJavaMethod.METHOD_INIT.equals(name)) {
            code.invokespecial(cp.addMethodRef(owner, name, descriptor));
        } else if (method.isInterface()) {
            generateInterfaceCall(code, classWriter, owner, name, descriptor);
        } else {
            code.invokevirtual(cp.addMethodRef(owner, name, descriptor));
        }
    }

    /**
     * Get the class that has the functions of the innermost namespace that declares the name.
     *
     * @param compiler the compiler
     * @param name     the name of the function
     * @return the internal name of the class or null if there is no such function
     */
    public static String getFunctionOwner(ByteCodeCompiler compiler, String name) {
        var registry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        String packageName = compiler.getMemory().getScopedPackage().getCurrentPackage();
        while (true) {
            boolean isDeclared = registry.getFunctions(packageName).stream()
                    .anyMatch(fnDecl -> name.equals(fnDecl.getIdent().getSym()));
            if (isDeclared) {
                String className = registry.getDummyClassName(packageName);
                return packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            }
            if (packageName.isEmpty()) {
                return null;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Get an exception for a call without a matching method.
     *
     * @param compiler the compiler
     * @param ast      the call
     * @param name     the name of the method
     * @param args     the arguments
     * @return the exception
     */
    public static Swc4jByteCodeCompilerException getNotFoundException(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<Argument> args) {
        return new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                "Method not found: " + name + " with argument types " + args);
    }

    /**
     * Check if there is a function with a name in the current namespace or in one of the outer namespaces.
     *
     * @param compiler the compiler
     * @param name     the name of the function
     * @return true if the function is declared
     */
    public static boolean hasFunction(ByteCodeCompiler compiler, String name) {
        return getFunctionOwner(compiler, name) != null;
    }

    /**
     * Get an argument with the type that decides the overload selection. The type of a function literal is not final
     * before the method is known, so only the fact that it is a function is known.
     *
     * @param compiler the compiler
     * @param argExpr  the argument
     * @return the argument
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public static Argument inferArgument(ByteCodeCompiler compiler, ISwc4jAstExpr argExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(argExpr);
        if (expr instanceof Swc4jAstArrowExpr || expr instanceof Swc4jAstFnExpr
                || compiler.getFunctionTypeResolver().findReference(expr) != null) {
            return new Argument(expr, Argument.TYPE_FUNCTION);
        }
        if (compiler.getTypeResolver().isUndefined(expr)) {
            return new Argument(expr, Argument.TYPE_UNDEFINED);
        }
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        return new Argument(expr, type == null ? CodeBuilder.TYPE_NULL : type);
    }

    /**
     * Get the arguments of a call with their types.
     *
     * @param compiler    the compiler
     * @param args        the arguments
     * @param description the kind of the call for messages, e.g. "method calls"
     * @return the arguments
     * @throws Swc4jByteCodeCompilerException if an argument is spread
     */
    public static List<Argument> inferArguments(
            ByteCodeCompiler compiler, List<Swc4jAstExprOrSpread> args, String description)
            throws Swc4jByteCodeCompilerException {
        List<Argument> arguments = new ArrayList<>();
        for (Swc4jAstExprOrSpread arg : args) {
            if (arg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), arg,
                        "Spread arguments not supported in " + description);
            }
            arguments.add(inferArgument(compiler, arg.getExpr()));
        }
        return arguments;
    }
}
